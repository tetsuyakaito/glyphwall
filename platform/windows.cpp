#include <glyphfall/platform.hpp>
#include "wgl.hpp"
#include <glyphfall/ripple.hpp>
#include <algorithm>
#include <chrono>
#include <csignal>
#include <stdexcept>
#include <system_error>

namespace gf {
namespace {
using Clock = std::chrono::steady_clock;
using namespace std::chrono_literals;
constexpr auto primary = "Primary display";
constexpr auto hostClass = L"Glyphfall.Presentation";
constexpr UINT shellRequest = 0x052c;
constexpr DWORD positionFlags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;

// A monitor-sized WGL swap chain can enter exclusive fullscreen when the
// desktop receives focus, even on a disabled child behind DefView. Keep GL
// on the private anchor. Only Explorer's layered child receives the pixels.
struct ComposedFrame {
    BITMAPINFO info{};
    std::unique_ptr<unsigned char[]> pixels;

    void allocate(Size size) {
        auto& header = info.bmiHeader;
        header.biSize = sizeof header;
        header.biWidth = size.w;
        header.biHeight = size.h; // Bottom-up DIB matches OpenGL's first row.
        header.biPlanes = 1;
        header.biBitCount = 32;
        header.biCompression = BI_RGB;
        pixels = std::make_unique_for_overwrite<unsigned char[]>(size_t(size.w) * size.h * 4);
    }
    void copy(const Target& frame) {
        frame.bind();
        glReadBuffer(GL_COLOR_ATTACHMENT0);
        glReadPixels(0, 0, frame.size.w, frame.size.h, GL_BGRA, GL_UNSIGNED_BYTE, pixels.get());
        glBindFramebuffer(GL_FRAMEBUFFER, 0);
        checkGL("desktop readback");
    }
    bool publish(HWND child, Size size) const {
        HDC dest = GetDC(child);
        if (!dest)
            return false;
        int rows = SetDIBitsToDevice(dest, 0, 0, size.w, size.h, 0, 0, 0, size.h,
                                    pixels.get(), &info, DIB_RGB_COLORS);
        ReleaseDC(child, dest);
        return rows == size.h;
    }
};

DWORD owner(HWND window) {
    DWORD pid = 0;
    GetWindowThreadProcessId(window, &pid);
    return pid;
}
bool above(HWND first, HWND second) {
    // The order may be changing, so never walk an unbounded sibling chain.
    for (int i = 0; first && i < 512; ++i) {
        first = GetWindow(first, GW_HWNDNEXT);
        if (first == second)
            return true;
    }
    return false;
}
RECT primaryBounds() {
    MONITORINFO monitor{};
    monitor.cbSize = sizeof monitor;
    if (!GetMonitorInfoW(MonitorFromPoint({0, 0}, MONITOR_DEFAULTTOPRIMARY), &monitor) ||
        !(monitor.dwFlags & MONITORINFOF_PRIMARY))
        return {};
    return monitor.rcMonitor;
}
Size dimensions(RECT r) {
    return {int(r.right - r.left), int(r.bottom - r.top)};
}
bool covers(HWND window, const RECT& bounds) {
    RECT r{};
    return IsWindowVisible(window) && GetWindowRect(window, &r) && r.left <= bounds.left &&
           r.top <= bounds.top && r.right >= bounds.right && r.bottom >= bounds.bottom;
}
struct Shell {
    HWND parent = nullptr, icons = nullptr, wallpaper = nullptr;
    bool raised() const { return parent != wallpaper; }
    bool valid(HWND surface, const RECT& bounds) const {
        const auto pid = owner(GetShellWindow());
        RECT actual{};
        if (!pid || owner(surface) != GetCurrentProcessId() || owner(parent) != pid ||
            owner(icons) != pid || owner(wallpaper) != pid ||
            GetParent(surface) != parent || !covers(parent, bounds) ||
            !GetWindowRect(surface, &actual) || !EqualRect(&actual, &bounds))
            return false;
        if (raised())
            return GetParent(icons) == parent && GetParent(wallpaper) == parent &&
                   above(icons, surface) && above(surface, wallpaper);
        return GetParent(icons) != parent && above(GetParent(icons), parent);
    }
};

Shell locate(HWND progman, DWORD pid, const RECT& bounds) {
    // Raised desktop (recent Windows 11): the layered icon view and the
    // system background are siblings within a single Progman window.
    HWND icons = FindWindowExW(progman, nullptr, L"SHELLDLL_DefView", nullptr);
    HWND worker = FindWindowExW(progman, nullptr, L"WorkerW", nullptr);
    if (icons && worker && owner(icons) == pid && owner(worker) == pid &&
        (GetWindowLongPtrW(icons, GWL_EXSTYLE) & WS_EX_LAYERED) && above(icons, worker) &&
        covers(progman, bounds))
        return {progman, icons, worker};

    // Classic desktop: find the first full-size shell WorkerW below the
    // top-level window containing DefView. Ignore unrelated WorkerWs.
    HWND top = GetTopWindow(nullptr);
    icons = nullptr;
    for (int i = 0; top && i < 4096; ++i, top = GetWindow(top, GW_HWNDNEXT)) {
        if (owner(top) != pid)
            continue;
        wchar_t name[32]{};
        GetClassNameW(top, name, 32);
        const bool isWorker = wcscmp(name, L"WorkerW") == 0;
        if (top != progman && !isWorker)
            continue;
        if (auto view = FindWindowExW(top, nullptr, L"SHELLDLL_DefView", nullptr)) {
            if (owner(view) == pid)
                icons = view;
        } else if (icons && isWorker && covers(top, bounds)) {
            return {top, icons, top};
        }
    }
    return {};
}
Shell discover(const RECT& bounds) {
    const DWORD pid = owner(GetShellWindow());
    HWND progman = FindWindowW(L"Progman", nullptr);
    if (!pid || !progman || owner(progman) != pid)
        return {};
    if (auto found = locate(progman, pid, bounds); found.parent)
        return found;
    // Explorer's undocumented split request. Never send it before an
    // application actually has a wallpaper ready for presentation.
    DWORD_PTR result = 0;
    for (LPARAM phase : {0, 1}) {
        if (!SendMessageTimeoutW(progman, shellRequest, 0xd, phase,
                                 SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 300, &result))
            return {};
    }
    if (owner(progman) != pid || owner(GetShellWindow()) != pid)
        return {};
    return locate(progman, pid, bounds);
}
} // namespace

struct Desktop::Impl {
    native::WglContext context;
    HANDLE frameTimer = nullptr;
    HWND watcher = nullptr, window = nullptr;
    HDC dc = nullptr;
    ComposedFrame frame;
    Shell shell;
    RECT bounds{};
    Size size{};
    bool diagnostic = false, requested = false, shown = false;
    std::string error;
    uint64_t generation = 0;
    UINT taskbarCreated = RegisterWindowMessageW(L"TaskbarCreated");
    Clock::time_point checkAt{};
    std::chrono::milliseconds backoff = 250ms;

    static LRESULT CALLBACK procedure(HWND hwnd, UINT message, WPARAM w, LPARAM l) {
        auto* self = reinterpret_cast<Impl*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
        if (message == WM_NCCREATE) {
            self = static_cast<Impl*>(reinterpret_cast<CREATESTRUCTW*>(l)->lpCreateParams);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(self));
        }
        if (!self)
            return DefWindowProcW(hwnd, message, w, l);
        if (message == WM_DISPLAYCHANGE || message == WM_DPICHANGED ||
            message == WM_POWERBROADCAST || message == WM_SETTINGCHANGE ||
            (self->taskbarCreated && message == self->taskbarCreated)) {
            if (message == WM_DISPLAYCHANGE && !self->diagnostic && self->shown) {
                // Prevent the previous rectangle extending onto a secondary
                // monitor while waiting for the new primary layout.
                self->shown = false;
                ShowWindow(self->window, SW_HIDE);
            }
            self->checkAt = {};
            ++self->generation;
        }
        if (hwnd == self->window) {
            switch (message) {
            case WM_NCHITTEST:
                if (!self->diagnostic)
                    return HTTRANSPARENT;
                break;
            case WM_MOUSEACTIVATE:
                if (!self->diagnostic)
                    return MA_NOACTIVATE;
                break;
            case WM_ERASEBKGND:
                return 1;
            case WM_PAINT:
                ValidateRect(hwnd, nullptr);
                ++self->generation;
                return 0;
            case WM_SIZE:
                if (self->diagnostic && w != SIZE_MINIMIZED && LOWORD(l) && HIWORD(l)) {
                    self->size = {LOWORD(l), HIWORD(l)};
                    ++self->generation;
                }
                break;
            case WM_CLOSE:
                if (self->diagnostic)
                    std::raise(SIGINT);
                return 0;
            case WM_DESTROY:
                self->releaseSurface();
                self->checkAt = {};
                break;
            }
        }
        return DefWindowProcW(hwnd, message, w, l);
    }
    explicit Impl(const std::string& backend) {
#ifdef GLYPHFALL_DIAGNOSTICS
        diagnostic = backend == "diagnostic";
#endif
        if (!diagnostic && backend != "auto" && backend != "windows")
            throw std::invalid_argument("Expected backend auto or windows");
        WNDCLASSW wc{};
        // Layered children cannot use CS_OWNDC.
        wc.hInstance = GetModuleHandleW(nullptr);
        wc.lpfnWndProc = procedure;
        wc.lpszClassName = hostClass;
        wc.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
        if (!RegisterClassW(&wc) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS)
            throw std::runtime_error("Cannot register Glyphfall presentation class");
        // Child windows do not receive top-level shell broadcasts.
        watcher = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, hostClass, L"", WS_POPUP,
                                  0, 0, 0, 0, nullptr, nullptr, wc.hInstance, this);
        if (!watcher)
            throw std::runtime_error("Cannot listen for Windows display changes");
        frameTimer = CreateWaitableTimerExW(nullptr, nullptr, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                                             TIMER_MODIFY_STATE | SYNCHRONIZE);
        if (diagnostic)
            size = {960, 600};
    }
    ~Impl() {
        detach();
        DestroyWindow(watcher);
        if (frameTimer)
            CloseHandle(frameTimer);
    }
    void releaseSurface() {
        frame.pixels.reset();
        if (dc) {
            context.park();
            ReleaseDC(window, dc);
            dc = nullptr;
        }
        window = nullptr;
        shown = false;
    }
    void detach() {
        // Explorer may already have destroyed the parent. Never act on a
        // recycled HWND, and do not depend on WM_DESTROY for stale handles.
        if (window && GetWindowThreadProcessId(window, nullptr) == GetCurrentThreadId() &&
            GetWindowLongPtrW(window, GWLP_USERDATA) == reinterpret_cast<LONG_PTR>(this))
            DestroyWindow(window);
        if (window)
            releaseSurface();
        shell = {};
    }
    void failed(const char* reason) {
        detach();
        error = reason;
        checkAt = Clock::now() + backoff;
        backoff = std::min(backoff * 2, 15000ms);
    }
    bool create() {
        if (diagnostic) {
            RECT rect{0, 0, size.w, size.h};
            AdjustWindowRectEx(&rect, WS_OVERLAPPEDWINDOW, FALSE, 0);
            window = CreateWindowExW(0, hostClass, L"Glyphfall diagnostic", WS_OVERLAPPEDWINDOW,
                                     CW_USEDEFAULT, CW_USEDEFAULT, dimensions(rect).w, dimensions(rect).h,
                                     nullptr, nullptr, GetModuleHandleW(nullptr), this);
        } else {
            shell = discover(bounds);
            if (!shell.parent)
                return false;
            RECT client = bounds;
            SetLastError(ERROR_SUCCESS);
            if (!MapWindowPoints(nullptr, shell.parent, reinterpret_cast<POINT*>(&client), 2) &&
                GetLastError() != ERROR_SUCCESS)
                return false;
            DWORD ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT |
                       WS_EX_NOPARENTNOTIFY | WS_EX_LAYERED;
            // Never create a top-level wallpaper, even transiently.
            window = CreateWindowExW(ex, hostClass, L"Glyphfall",
                                     WS_CHILD | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                                     client.left, client.top, size.w, size.h, shell.parent, nullptr,
                                     GetModuleHandleW(nullptr), this);
            if (!window || !SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA))
                return false;
            if (!SetWindowPos(window, shell.raised() ? shell.icons : HWND_BOTTOM, client.left,
                              client.top, size.w, size.h, positionFlags) || !shell.valid(window, bounds))
                return false;
            frame.allocate(size);
            return true;
        }
        return window && (dc = GetDC(window)) && context.bind(dc);
    }
    void refresh() {
        if (Clock::now() < checkAt)
            return;
        checkAt = Clock::now() + 2s;
        if (!diagnostic) {
            bounds = primaryBounds();
            if (IsRectEmpty(&bounds)) {
                failed("Primary monitor unavailable. Retry when connected.");
                return;
            }
            size = dimensions(bounds);
            if (window && (!shell.valid(window, bounds) || (shown && !IsWindowVisible(window))))
                detach();
        }
        if (!requested || window)
            return;
        if (!create()) {
            failed("Cannot attach the OpenGL surface behind desktop icons. Retry when Explorer is ready.");
            return;
        }
        ++generation;
        error.clear();
        backoff = 250ms;
    }
};

Desktop::Desktop(std::string backend) {
    if (!SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2))
        throw std::runtime_error("Per-monitor DPI awareness is unavailable");
    p = std::make_unique<Impl>(backend);
    p->refresh();
}
Desktop::~Desktop() = default;
std::string Desktop::backend() const {
    return p->diagnostic ? "diagnostic" : "windows";
}
std::vector<Output> Desktop::outputs() const {
    p->refresh();
    return {{primary, p->size, !p->requested || (p->window && !IsIconic(p->window))}};
}
std::optional<std::array<float, 2>> Desktop::cursor(const std::string&) const {
    POINT point{};
    if (!GetCursorPos(&point) || !PtInRect(&p->bounds, point))
        return {};
    return normalizeCursor(point.x, point.y, p->bounds.left, p->bounds.top, p->size);
}
void Desktop::begin(const std::string&) {
    if (!p->requested) {
        p->requested = true;
        p->checkAt = {};
        p->refresh();
    }
}
void Desktop::submit(const Target& frame) {
    if (!p->window)
        return;
    if (p->diagnostic)
        frame.present();
    else if (frame.size != p->size)
        p->failed("Desktop size changed. Retrying.");
    else
        p->frame.copy(frame);
}
void Desktop::present(const std::string&) {
    if (!p->window)
        return;
    if (!(p->diagnostic ? SwapBuffers(p->dc) : p->frame.publish(p->window, p->size))) {
        p->failed("Desktop presentation failed. Retry to recreate the surface.");
        return;
    }
    if (!p->shown) {
        if (!p->diagnostic && !p->shell.valid(p->window, p->bounds)) {
            p->failed("The desktop changed before presentation. Retrying.");
            return;
        }
        if (p->diagnostic)
            ShowWindow(p->window, SW_SHOWNOACTIVATE);
        else if (!SetWindowPos(p->window, p->shell.raised() ? p->shell.icons : HWND_BOTTOM,
                               0, 0, 0, 0, positionFlags | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE) ||
                 !p->shell.valid(p->window, p->bounds)) {
            p->failed("Desktop stacking order changed. Retrying.");
            return;
        }
        p->shown = true;
    }
}
bool Desktop::visible() const {
    return p->shown && IsWindowVisible(p->window) && !IsIconic(p->window);
}
std::string Desktop::hostError() const {
    return p->error;
}
uint64_t Desktop::generation() const {
    return p->generation;
}
void Desktop::retry() {
    p->backoff = 250ms;
    p->checkAt = {};
    ++p->generation;
}
void Desktop::hide() {
    p->requested = false;
    if (!p->diagnostic)
        p->detach();
    else if (p->window)
        ShowWindow(p->window, SW_HIDE);
    p->shown = false;
    p->error.clear();
}
void Desktop::dispatch(intptr_t controlFd, int timeoutMs) {
    HANDLE event = reinterpret_cast<HANDLE>(controlFd);
    p->refresh();
    auto remaining = std::chrono::ceil<std::chrono::milliseconds>(p->checkAt - Clock::now());
    int delay = int(std::clamp(remaining, 0ms, 15000ms).count());
    if (timeoutMs >= 0)
        delay = std::min(delay, timeoutMs);
    // The ordinary Windows wait can round a frame deadline by an entire
    // scheduler tick. Use one local timer without changing OS timer resolution.
    HANDLE handles[2]{event};
    DWORD count = event && event != INVALID_HANDLE_VALUE ? 1 : 0;
    DWORD timeout = delay;
    if (p->frameTimer && delay > 0 && delay < 200) {
        LARGE_INTEGER due{};
        due.QuadPart = -10000LL * delay;
        if (SetWaitableTimer(p->frameTimer, &due, 0, nullptr, nullptr, FALSE)) {
            handles[count++] = p->frameTimer;
            timeout = INFINITE;
        }
    }
    if (MsgWaitForMultipleObjectsEx(count, handles, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) ==
        WAIT_FAILED)
        throw std::system_error(GetLastError(), std::system_category(), "Wait for desktop events");
    MSG msg;
    for (int i = 0; i < 128 && PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE); ++i) {
        if (msg.message == WM_QUIT) {
            std::raise(SIGINT);
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
} // namespace gf
