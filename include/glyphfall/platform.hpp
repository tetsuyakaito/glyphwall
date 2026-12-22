#pragma once
#include <glyphfall/scene.hpp>
#include <optional>
namespace gf {
struct Output {
    std::string name;
    Size size;
    bool ready;
};
class Desktop {
    struct Impl;
    std::unique_ptr<Impl> p;

  public:
    // backend auto|wayland|x11. Make one OpenGL 4.3 core context current on return
    // and keep it current through dispatch and output removal, even if no outputs.
    explicit Desktop(std::string backend);
    ~Desktop();
    std::string backend() const;
    std::vector<Output> outputs() const; // configured, ready if can draw
    std::optional<std::array<float, 2>> cursor(const std::string& name) const;
    void
    begin(const std::string& name); // lazy create selected native window as needed, bind default FBO
    void present(const std::string& name); // publish the submitted frame, request callback
#ifdef _WIN32
    void submit(const Target& frame);
    bool visible() const;
    std::string hostError() const;
    void retry();
    void hide();
    uint64_t generation() const;
    void dispatch(intptr_t controlFd, int timeoutMs);
#else
    void submit(const Target& frame) { frame.present(); }
    void dispatch(int controlFd,
                  int timeoutMs); // poll native + control, return on either or timeout (-1 allowed)
#endif
};
} // namespace gf
