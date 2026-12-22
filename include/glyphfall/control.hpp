#pragma once
#include <glyphfall/app.hpp>
#include <functional>
namespace gf {
// The transports carry exactly one versioned JSON request per connection.
inline Options controlOptions(const Json& packet) {
    if (packet.at("version") != 1)
        throw std::runtime_error("Unsupported protocol");
    Options options(packet.at("args").get<Args>());
    if (options.command == "capture" || options.command == "daemon")
        throw std::runtime_error("Not a client command");
    return options;
}
inline Args controlArguments(const Options& options) {
    Args args{options.command};
    for (const auto& [k, v] : options.values.items()) {
        if (k == "mouse-ripple") {
            bool enabled = v.is_boolean() ? v.get<bool>() : v.get<std::string>() == "true";
            args.push_back(enabled ? "--mouse-ripple" : "--no-mouse-ripple");
            continue;
        }
        args.push_back("--" + k);
        if (k != "json" && k != "mono" && k != "color" && k != "spaces" && k != "no-spaces" &&
            k != "replay" && k != "mouse-ripple" && k != "no-mouse-ripple") {
            args.push_back(v.get<std::string>());
        }
    }
    for (const auto& file : options.paths)
        args.push_back(utf8(std::filesystem::absolute(pathFromUtf8(file))));
    return args;
}
#ifdef _WIN32
using ControlHandle = intptr_t;
#else
using ControlHandle = int;
#endif
struct Peer {
    ControlHandle fd;
    explicit Peer(ControlHandle socket) : fd(socket) {}
    ~Peer();
    void reply(Json data) const;
};
using Client = std::shared_ptr<Peer>;
#ifdef _WIN32
Json request(const Args&, int timeoutMs);
bool startDaemon(bool restore);
bool stopOwnedDaemon();
std::wstring sessionName();
bool siblingProcess(unsigned long pid, const wchar_t* file);
bool launchSibling(const wchar_t* file, const std::wstring& arguments);
#else
Client openControl(bool nonblocking);
Json readReply(int fd);
#endif
class Socket {
#ifdef _WIN32
    struct Impl;
    std::unique_ptr<Impl> p;
#else
    Path path;
    int lock = -1;
#endif

  public:
    ControlHandle fd = -1;
    Socket();
    ~Socket();
    void acceptOne(const std::function<void(Client, Options)>&);
};
Path xdgPath(bool state);
} // namespace gf
