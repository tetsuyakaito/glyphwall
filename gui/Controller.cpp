#include "Controller.hpp"
#include "Bridge.hpp"
#include "Preview.hpp"
#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QProcess>
#include <QQmlEngine>
#include <QQuickImageProvider>
#include <QSaveFile>
#include <QScreen>
#include <QTimer>
#include <QDeadlineTimer>
#include <optional>
#include <set>
#ifdef Q_OS_WIN
#include <qt_windows.h>
namespace gf {
void saveDefaultsWindows(const QString&, const QByteArray&);
}
#else
#include <sys/stat.h>
#endif

namespace {
using namespace gf;
using Geometry = QMap<QString, QSize>;
QString str(const std::string& s) {
    return QString::fromStdString(s);
}
QString configFile() {
    return str(utf8(xdgPath(false)));
}

Json readConfig() {
    auto path = configFile();
    QFile f(path);
    if (QFileInfo(path).isSymLink())
        throw std::runtime_error("Config is a symbolic link. Edit the original directly.");
    if (!f.exists())
        return Json::object();
    if (!f.open(QIODevice::ReadOnly))
        throw std::runtime_error(f.errorString().toStdString());
    if (f.size() > 1024 * 1024)
        throw std::runtime_error("Config file is too large.");
    auto j = Json::parse(f.readAll().toStdString());
    parseConfig(j);
    return j;
}

QVariantMap fields(const Settings& settings) {
    auto json = serializeSettings(settings);
    json["cols"] = settings.cols;
    return QJsonDocument::fromJson(QByteArray::fromStdString(json.dump())).toVariant().toMap();
}

struct Revision {
    quint64 device, inode;
    qint64 bytes, seconds, nanos, changed, changeNanos;
    bool operator==(const Revision&) const = default;
};
std::optional<Revision> revision(const QString& name) {
#ifdef Q_OS_WIN
    if (name.isEmpty() || !QFileInfo(name).isFile())
        return {};
    HANDLE file = CreateFileW(reinterpret_cast<LPCWSTR>(name.utf16()), GENERIC_READ,
                              FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                              nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return {};
    BY_HANDLE_FILE_INFORMATION id{};
    FILE_BASIC_INFO times{};
    bool valid = GetFileInformationByHandle(file, &id) &&
                 GetFileInformationByHandleEx(file, FileBasicInfo, &times, sizeof times);
    CloseHandle(file);
    if (!valid)
        return {};
    return Revision{id.dwVolumeSerialNumber, (quint64(id.nFileIndexHigh) << 32) | id.nFileIndexLow,
                    (qint64(id.nFileSizeHigh) << 32) | id.nFileSizeLow,
                    times.LastWriteTime.QuadPart, 0, times.ChangeTime.QuadPart, 0};
#else
    struct stat st{};
    if (name.isEmpty() || ::stat(QFile::encodeName(name).constData(), &st) != 0 ||
        !S_ISREG(st.st_mode) || !QFileInfo(name).isReadable())
        return {};
    return Revision{st.st_dev,          st.st_ino,         st.st_size,        st.st_mtim.tv_sec,
                    st.st_mtim.tv_nsec, st.st_ctim.tv_sec, st.st_ctim.tv_nsec};
#endif
}
Geometry localOutputs() {
    Geometry result;
#ifdef Q_OS_WIN
    if (auto screen = QGuiApplication::primaryScreen())
        result["Primary display"] = screen->size() * screen->devicePixelRatio();
#else
    for (auto screen : QGuiApplication::screens()) {
        QString name = screen->name();
        if (name.isEmpty())
            name = "Screen " + QString::number(result.size() + 1);
        result[name] = screen->size() * screen->devicePixelRatio();
    }
#endif
    if (result.empty())
        result["Fallback"] = QSize(1920, 1080);
    return result;
}
struct Selection {
    QString source, target;
    Revision file;
    Geometry geometry;
    Settings settings;
    static Args withSettings(Args a, const QString& target, const Settings& settings,
                             bool supportsMax = true, bool supportsRipple = true,
                             const std::set<std::string>* only = nullptr) {
        auto map = serializeSettings(settings);
        if (!supportsMax)
            map.erase("max-cols");
        if (!supportsRipple) {
            map.erase("mouse-ripple");
            map.erase("ripple-radius");
            map.erase("ripple-strength");
        }
        if (!target.isEmpty())
            a.insert(a.end(), {"--output", target.toStdString()});
        if (!settings.cols && (!only || only->contains("cols")))
            a.insert(a.end(), {"--cols", "auto"});
        for (auto& [k, v] : map.items()) {
            if (only && !only->contains(k))
                continue;
            if (k == "mono")
                a.push_back(settings.mono ? "--mono" : "--color");
            else if (k == "spaces")
                a.push_back(settings.spaces ? "--spaces" : "--no-spaces");
            else if (k == "mouse-ripple")
                a.push_back(settings.mouseRipple ? "--mouse-ripple" : "--no-mouse-ripple");
            else
                a.insert(a.end(), {"--" + k, v.is_string() ? v.get<std::string>() : v.dump()});
        }
        return a;
    }
};
// Synchronous in-memory access only. The preview worker delivers frames by
// queued signal and QML requests the latest copy on the GUI thread.
class Images final : public QQuickImageProvider {
    std::shared_ptr<QImage> image;

  public:
    explicit Images(std::shared_ptr<QImage> i) : QQuickImageProvider(Image), image(std::move(i)) {}
    QImage requestImage(const QString&, QSize* size, const QSize&) override {
        if (size)
            *size = image->size();
        return *image;
    }
};
} // namespace

struct Controller::Impl {
    Controller* q;
    Preview renderer;
    QTimer ticker, editTimer;
    Settings options;
    bool liveSupported = false, rippleSupported = false, updating = false;
    quint64 editId = 0;
    std::set<std::string> pendingEdits;
    int minutes = 2, applyMinutes = 2, count = 0;
    bool rotationSupported = false, followNext = false;
    QString liveNote, reason, hostError;
    QString path, target, info, note, url;
    Geometry screens = localOutputs();
    QMap<QString, Json> live;
    bool connected = false, paused = false, compatible = false, rendering = false, ready = false,
         stale = false, busy = false, error = false;
    quint64 serial = 0, frameNumber = 0;
    double progress = 0;
    std::shared_ptr<QImage> image = std::make_shared<QImage>();
    std::shared_ptr<const Selection> ticket;
    Bridge* poll = nullptr;

    explicit Impl(Controller* owner) : q(owner) {
        try {
            options = parseConfig(readConfig());
        } catch (const std::exception& e) {
            info = "Config error: " + QString::fromUtf8(e.what());
            error = true;
        }
        editTimer.setInterval(220);
        editTimer.setSingleShot(true);
        QObject::connect(&editTimer, &QTimer::timeout, q, [this] { updateWallpaper(); });
        QObject::connect(&renderer, &Preview::frame, q,
                         [this](quint64 id, QImage next, double fraction, QString label) {
                             if (id != serial || !rendering)
                                 return;
                             *image = std::move(next);
                             if (info == "Preparing preview…")
                                 info = "Previewing…";
                             progress = fraction;
                             url = "image://preview/" + QString::number(++frameNumber);
                             note = label;
                             stale = false;
                             emit q->changed();
                         });
        QObject::connect(&renderer, &Preview::finished, q, [this](quint64 id, QString failure) {
            if (id != serial || !rendering)
                return;
            rendering = false;
            if (!failure.isEmpty()) {
                invalidate("Preview failed: " + failure, true);
                return;
            }
            if (!valid())
                return;
            ready = true;
            progress = 1;
            message("Preview ready");
        });
        QObject::connect(&ticker, &QTimer::timeout, q, [this] {
            valid();
            q->refresh();
        });
        ticker.start(1200);
    }
    QString name() const {
        return !target.isEmpty() ? target : screens.isEmpty() ? QString{} : screens.firstKey();
    }
    Geometry mapping() const {
        if (target.isEmpty())
            return screens;
        if (!screens.contains(target))
            return {};
        return {{target, screens.value(target)}};
    }
    void message(QString text, bool bad = false) {
        info = text;
        error = bad;
        emit q->changed();
    }
    void invalidate(QString why, bool bad = false) {
        ++serial;
        if (rendering)
            renderer.cancel();
        rendering = ready = false;
        stale = !url.isEmpty();
        progress = 0;
        ticket.reset();
        message(why, bad);
    }
    bool valid() {
        if (!ticket)
            return false;
        if (ticket->file != revision(path))
            invalidate("File changed or missing. Check the selection and retry.", true);
        else if (ticket->geometry != mapping())
            invalidate("Output changed or missing. Check the selection and retry.", true);
        return bool(ticket);
    }
    // Only identity and physical geometry matter to a completed incoming
    // preview. A different PTS or the transition to a live outgoing source is OK.
    bool update(Reply& r) {
        Geometry next;
        QMap<QString, Json> states;
        bool canOverride = false, canRipple = false, isPaused = false;
        const auto before = q->activePath();
        int nextCount = 0, interval = 0;
        if (r.error.isEmpty()) {
            try {
                auto& outputs = r.data.at("outputs");
                if (!outputs.is_array())
                    throw std::runtime_error("Expected output list");
                for (auto& o : outputs) {
                    auto n = str(o.at("output").get<std::string>());
                    auto size = o.at("size");
                    QSize s(size.at(0).get<int>(), size.at(1).get<int>());
                    if (n.isEmpty() || next.contains(n) || s.isEmpty())
                        throw std::runtime_error("Invalid output");
                    if (!o.value("source", Json("")).is_string() || !o.value("pts", Json(0)).is_number())
                        throw std::runtime_error("Invalid active source");
                    next[n] = s;
                    states[n] = o;
                }
                canOverride = r.data.value("explicit_overrides", false);
                liveSupported = r.data.value("live_settings", false);
                canRipple = r.data.value("mouse_ripple", false);
                isPaused = r.data.value("manual_paused", r.data.value("paused", false));
                reason = str(r.data.value("reason", std::string{}));
                hostError = str(r.data.value("host_error", std::string{}));
                if (r.data.value("unloaded", false))
                    hostError = "Stopped · Windows background visible";
                else if (r.data.contains("visible") && !r.data.value("visible", false) && hostError.isEmpty())
                    hostError = "Waiting for desktop surface";
                rotationSupported = r.data.contains("interval_minutes");
                nextCount =
                    r.data.value("playlist_active", true) ? r.data.value("playlist_count", 0) : 0;
                interval = r.data.value("interval_minutes", 0);
            } catch (const std::exception& e) {
                r.error = "Invalid daemon status: " + QString::fromUtf8(e.what());
            }
        }
        connected = r.error.isEmpty();
        count = connected ? nextCount : 0;
        if (count > 1 && !busy)
            minutes = interval;
        compatible = connected && canOverride;
        rippleSupported = connected && canRipple;
        paused = connected && isPaused;
        live = connected ? states : QMap<QString, Json>{};
        screens = connected ? next : localOutputs();
        if (!hasWallpaper() || !liveSupported)
            cancelEdit();
        valid();
        auto current = q->activePath();
        if (connected && !busy && !current.isEmpty()) {
            if (!rendering && (followNext || (current != before && path == before && !before.isEmpty())))
                emit q->followPlayback(current);
            followNext = false;
        }
        emit q->changed();
        return connected;
    }
    void transmit(Args args, std::function<void(Reply)> done) {
        auto b = new Bridge(q);
        b->send(std::move(args), std::move(done));
    }
    void stopPoll() {
        delete poll;
        poll = nullptr;
    }
    bool hasWallpaper() const {
        for (auto it = live.cbegin(); it != live.cend(); ++it)
            if ((target.isEmpty() || target == it.key()) && !it->value("source", std::string{}).empty())
                return true;
        return false;
    }
    void cancelEdit() {
        ++editId;
        editTimer.stop();
        pendingEdits.clear();
        liveNote.clear();
    }
    void queueEdit(const std::string& key) {
        if (!hasWallpaper() || !liveSupported)
            return;
        if (!rippleSupported &&
            (key == "mouse-ripple" || key == "ripple-radius" || key == "ripple-strength")) {
            liveNote = "Restart daemon for Mouse Ripple";
            return;
        }
        ++editId;
        pendingEdits.insert(key);
        liveNote = "Updating wallpaper…";
        editTimer.start();
    }
    void updateWallpaper() {
        // Coalesce repeated steps and keep only one live request in flight.
        // No filename is sent here, even if the user is browsing another file.
        if (pendingEdits.empty() || !hasWallpaper() || !liveSupported)
            return;
        if (updating || busy) {
            editTimer.start();
            return;
        }
        stopPoll();
        updating = true;
        // Apply uses the whole picker profile; live edits must leave each output's
        // other settings alone, even when those differ from the picker defaults.
        auto args = Selection::withSettings({"adjust"}, target, options, true, rippleSupported,
                                            &pendingEdits);
        pendingEdits.clear();
        transmit(std::move(args), [this, id = editId](Reply reply) {
            updating = false;
            if (id == editId) {
                if (!reply.error.isEmpty() || !reply.data.contains("ok") || reply.data["ok"] != true) {
                    liveNote = "Live update failed";
                    message(reply.error.isEmpty() ? "Missing settings acknowledgement." : reply.error,
                            true);
                } else {
                    liveNote = "Live · Wallpaper updated";
                    emit q->changed();
                }
            }
            q->refresh();
        });
    }
    void finish(QString text, bool bad = false) {
        busy = false;
        message(text, bad);
    }
    void sendCommand(Args args) {
        stopPoll();
        busy = true;
        bool applying = args.front() == "set";
        bool navigate = args.front() == "next" || args.front() == "prev" || args.front() == "playlist";
        if (applying || navigate || args.front() == "stop")
            cancelEdit();
        message(applying ? "Applying…" : "Waiting for daemon…");
        transmit(std::move(args), [this, applying, navigate, selected = path](Reply reply) {
            if (reply.timeout) {
                message("Command timed out. Checking status…", true);
                transmit({"status", "--json"}, [this](Reply status) {
                    update(status);
                    finish("Command timed out. Check the desktop before retrying.", true);
                });
                return;
            }
            if (!reply.error.isEmpty())
                finish(reply.error, true);
            else if (!reply.data.contains("ok") || reply.data["ok"] != true)
                finish("Missing daemon acknowledgement.", true);
            else {
                followNext = navigate && path == selected;
                finish(applying
                           ? (paused ? "Selection accepted · Playback paused" : "Selection accepted")
                           : "Command accepted");
            }
            q->refresh();
        });
    }
    void preflight(std::shared_ptr<const Selection> request, QDeadlineTimer deadline,
                   bool started = false) {
        if (ticket != request || !valid()) {
            finish("Selection changed. Check the selection and retry.", true);
            return;
        }
        if (deadline.hasExpired()) {
            finish("Timed out waiting for Glyphfall and its outputs.", true);
            return;
        }
        transmit({"status", "--json"}, [this, request, deadline, started](Reply r) mutable {
            if (ticket != request || !valid()) {
                finish("Selection changed. Check the selection and retry.", true);
                return;
            }
            if (r.absent && !started) {
                // Only a verified missing endpoint permits automatic startup.
#ifdef Q_OS_WIN
                if (!gf::startDaemon(false)) {
#else
                if (!QProcess::startDetached(QCoreApplication::applicationDirPath() + "/glyphfall",
                                             {"daemon"})) {
#endif
                    finish("Cannot start the matching glyphfall binary beside this picker.", true);
                    return;
                }
                started = true;
                message("Starting Glyphfall…");
            } else if (!r.error.isEmpty() && !r.absent) {
                finish(r.error, true);
                return;
            }
            if (r.absent || (r.data.contains("outputs") && r.data["outputs"].is_array() &&
                             r.data["outputs"].empty())) {
                QTimer::singleShot(125, q, [this, request, deadline, started] {
                    preflight(request, deadline, started);
                });
                return;
            }
            if (!update(r)) {
                finish(r.error, true);
                return;
            }
            if (ticket != request || !valid()) {
                finish("Output or file changed. Check the selection and retry.", true);
                return;
            }
            if (!compatible && (!request->settings.cols || !request->settings.spaces)) {
                finish("Older daemon cannot guarantee Auto or Spaces off. Restart with the matching "
                       "glyphfall.",
                       true);
                return;
            }
            if (!liveSupported && !request->settings.cols) {
                finish("Restart the matching daemon to use Max columns, or choose fixed columns.", true);
                return;
            }
            if (!rippleSupported && request->settings.mouseRipple) {
                finish("Restart the matching daemon to use Mouse Ripple.", true);
                return;
            }
            auto args = Selection::withSettings({"set", request->source.toStdString()}, request->target,
                                                request->settings, liveSupported, rippleSupported);
            if (rotationSupported)
                args.insert(args.end(), {"--interval-minutes", std::to_string(applyMinutes)});
            sendCommand(std::move(args));
        });
    }
};

Controller::Controller(QObject* parent) : QObject(parent), d(std::make_unique<Impl>(this)) {
    refresh();
}
Controller::~Controller() = default;
void Controller::install(QQmlEngine* engine) {
    engine->addImageProvider("preview", new Images(d->image));
}
QString Controller::source() const {
    return d->path;
}
QString Controller::sourceName() const {
    return QFileInfo(d->path).fileName();
}
QString Controller::performanceReason() const {
    return d->connected ? d->reason : QString{};
}
QString Controller::liveStatus() const {
    if (!d->connected)
        return "Offline · Edit before preview";
    if (!d->hasWallpaper())
        return "No active wallpaper";
    if (!d->hostError.isEmpty())
        return d->hostError;
    if (!d->liveSupported)
        return "Restart daemon for live edits";
    if (!d->liveNote.isEmpty())
        return d->liveNote;
    return "Edits apply to current wallpaper";
}
QString Controller::message() const {
    return d->info;
}
QString Controller::frameUrl() const {
    return d->url;
}
QString Controller::note() const {
    return d->note;
}
QString Controller::reference() const {
    auto n = d->name();
    auto s = d->screens.value(n);
    if (s.isEmpty())
        return n.isEmpty() ? "No outputs" : n + " · Unavailable";
    return QString("%1 · %2×%3").arg(n).arg(s.width()).arg(s.height());
}
int Controller::intervalMinutes() const {
    return d->minutes;
}
int Controller::playlistCount() const {
    return d->count;
}
QString Controller::activePath() const {
    auto it = d->live.constFind(d->name());
    return it == d->live.constEnd() ? QString{} : str(it->value("source", std::string{}));
}
QString Controller::activeName() const {
    return QFileInfo(activePath()).fileName();
}
QString Controller::target() const {
    return d->target;
}
QStringList Controller::outputs() const {
    return d->screens.keys();
}
int Controller::autoCols() const {
    auto s = d->screens.value(d->name());
    if (s.isEmpty())
        return 0;
    return gf::automaticColumns({s.width(), s.height()}, d->options);
}
bool Controller::online() const {
    return d->connected;
}
bool Controller::paused() const {
    return d->paused;
}
bool Controller::rendering() const {
    return d->rendering;
}
bool Controller::stale() const {
    return d->stale;
}
bool Controller::canApply() const {
    return !d->busy && !d->rendering && !d->path.isEmpty() && !d->mapping().isEmpty() &&
           revision(d->path).has_value();
}
bool Controller::canReplay() const {
    return d->ready && canApply();
}
bool Controller::busy() const {
    return d->busy;
}
bool Controller::error() const {
    return d->error;
}
double Controller::progress() const {
    return d->progress;
}
QVariantMap Controller::settings() const {
    return fields(d->options);
}

void Controller::refresh() {
    if (d->busy || d->poll || d->updating)
        return;
    d->poll = new Bridge(this);
    d->poll->send({"status", "--json"}, [this](Reply r) {
        d->poll = nullptr;
        if (!d->update(r) && !r.absent && !d->busy)
            d->message(r.error, true);
        QString folder, file;
        if (d->count > 0 && r.data["playlist"].is_string()) {
            folder = str(r.data["playlist"].get<std::string>());
            const auto output = r.data["playlist_output"].is_string()
                                    ? str(r.data["playlist_output"].get<std::string>())
                                    : QString{};
            const auto state = d->live.value(output.isEmpty() ? d->name() : output);
            if (state.is_object())
                file = str(state.value("source", std::string{}));
        }
        emit statusReceived(folder, file);
    });
}
void Controller::choose(QString file) {
    d->path = file.isEmpty() ? QString{} : QFileInfo(file).absoluteFilePath();
    d->invalidate(file.isEmpty() ? "Choose a source" : "Ready to apply or preview");
}
void Controller::edit(QString key, QVariant v) {
    try {
        auto json = gf::serializeSettings(d->options);
        auto k = key.toStdString();
        if (key == "cols" && v.toString() == "0")
            json.erase("cols");
        else if (key == "mono" || key == "spaces")
            json[k] = v.toBool();
        else
            json[k] = v.toString().toStdString();
        auto options = gf::parseConfig(json);
        if (options == d->options)
            return;
        d->options = options;
        d->queueEdit(k);
        d->invalidate(d->path.isEmpty() ? "Choose a file to apply or preview."
                                        : "Settings changed. Apply or preview the selected file.");
    } catch (const std::exception& e) {
        d->invalidate(QString::fromUtf8(e.what()), true);
    }
}
void Controller::setTarget(QString n) {
    if (d->target == n)
        return;
    d->cancelEdit();
    d->target = n;
    d->invalidate("Output changed. Apply or preview again.");
}
void Controller::saveDefaults() {
    try {
        auto config = readConfig();
        auto file = configFile();
        if (QFileInfo::exists(file) && !QFileInfo(file).isWritable())
            throw std::runtime_error("Config is read-only.");
        if (!QDir().mkpath(QFileInfo(file).absolutePath()))
            throw std::runtime_error("Cannot create config directory.");
        config.update(gf::serializeSettings(d->options));
        if (!d->options.cols)
            config.erase("cols");
        auto bytes = QByteArray::fromStdString(config.dump(2) + "\n");
#ifdef Q_OS_WIN
        gf::saveDefaultsWindows(file, bytes);
#else
        QSaveFile f(file);
        if (!f.open(QIODevice::WriteOnly) || f.write(bytes) != bytes.size() || !f.commit())
            throw std::runtime_error(f.errorString().toStdString());
#endif
        d->message("Defaults saved for future starts.");
    } catch (const std::exception& e) {
        d->message("Cannot save defaults: " + QString::fromUtf8(e.what()), true);
    }
}
void Controller::preview() {
    if (d->busy || d->path.isEmpty())
        return;
    auto file = revision(d->path);
    auto screens = d->mapping();
    if (!file) {
        d->invalidate("File unavailable. Choose a readable local source.", true);
        return;
    }
    if (screens.isEmpty()) {
        d->invalidate("Output unavailable. Choose another display.", true);
        return;
    }
    d->renderer.cancel();
    d->ready = false;
    d->rendering = true;
    d->stale = !d->url.isEmpty();
    d->progress = 0;
    d->ticket = std::make_shared<const Selection>(d->path, d->target, *file, screens, d->options);
    PreviewRequest r;
    r.id = ++d->serial;
    r.root = resourceRoot();
    r.source = pathFromUtf8(d->path.toStdString());
    r.settings = d->options;
    auto size = screens.first();
    r.size = {size.width(), size.height()};
    auto it = d->live.constFind(d->name());
    if (it != d->live.constEnd()) {
        r.outgoing = pathFromUtf8(it->value("source", std::string{}));
        r.oldTime = it->value("pts", 0.);
        try {
            if (it->contains("settings"))
                r.oldSettings = gf::parseConfig(it->at("settings"));
            else if (auto width = it->value("width", 0); width >= 8 && width <= 1024)
                r.oldSettings.cols = width;
        } catch (const std::exception&) {
            r.oldSettings = {};
        }
    }
    d->renderer.start(std::move(r));
    d->message("Preparing preview…");
}
void Controller::replay() {
    if (canReplay())
        preview();
}
void Controller::cancel() {
    if (rendering())
        d->invalidate("Preview cancelled.");
}
void Controller::apply(bool fromFolder) {
    if (!canApply())
        return;
    if (d->ticket && !d->valid())
        return;
    if (!d->ticket) {
        const auto file = revision(d->path);
        if (!file) {
            d->invalidate("File unavailable. Choose a readable local source.", true);
            return;
        }
        d->ticket =
            std::make_shared<const Selection>(d->path, d->target, *file, d->mapping(), d->options);
    }
    d->stopPoll();
    d->busy = true;
    d->cancelEdit();
    d->applyMinutes = fromFolder ? d->minutes : 0;
    d->message("Checking desktop…");
    d->preflight(d->ticket, QDeadlineTimer(6000));
}
void Controller::setIntervalMinutes(int minutes) {
    if (busy() || minutes < 0 || minutes > 525600 || minutes == d->minutes)
        return;
    d->minutes = minutes;
    if (online() && d->rotationSupported && d->count > 1) {
        d->sendCommand({"rotation", "--interval-minutes", std::to_string(minutes)});
    } else {
        d->message(online() && !d->rotationSupported ? "Restart the daemon for folder rotation."
                   : minutes                         ? "Apply a file from a folder to start shuffling."
                                                     : "Automatic changes off.");
    }
}
void Controller::playback(QString command) {
    if (!online() || busy() || !QStringList{"next", "prev", "pause", "resume", "stop"}.contains(command))
        return;
    d->sendCommand({command.toStdString()});
}
void Controller::playlist(QString folder) {
    if (!online() || busy() || !QFileInfo(folder).isDir())
        return;
    Args args{"playlist", QFileInfo(folder).absoluteFilePath().toStdString()};
    if (d->rotationSupported) {
        args.insert(args.end(), {"--interval-minutes", std::to_string(d->minutes)});
        args = Selection::withSettings(std::move(args), d->target, d->options, true,
                                       d->rippleSupported);
    }
    d->sendCommand(std::move(args));
}
