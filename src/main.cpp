#include <glyphfall/app.hpp>
#include <iostream>
#include <algorithm>
using namespace gf;
#ifdef _WIN32
int wmain(int argc, wchar_t** argv) {
#else
int main(int argc, char** argv) {
#endif
    try {
        Args args;
        for (int i = 1; i < argc; ++i) {
#ifdef _WIN32
            auto bytes = Path(argv[i]).u8string();
            args.emplace_back(reinterpret_cast<const char*>(bytes.data()), bytes.size());
#else
            args.emplace_back(argv[i]);
#endif
        }
        if (args.empty() || std::find(args.begin(), args.end(), "--help") != args.end()) {
            std::cout << "glyphfall • live ASCII backgrounds\n";
#ifdef _WIN32
            std::cout << "  glyphfall daemon [--backend auto|windows] [--restore] [settings]\n"
                         "  glyphfall retry  (reattach primary display)\n";
#else
            std::cout << "  glyphfall daemon [--backend auto|wayland|x11] [settings]\n";
#endif
            std::cout << R"(  glyphfall set FILE [--interval-minutes N] [settings] [--output NAME] [--replay]
  glyphfall adjust [settings] [--output NAME]
  glyphfall playlist DIRECTORY [--interval-minutes N] [settings] [--output NAME]
  glyphfall rotation --interval-minutes N  (0 disables automatic changes)
  glyphfall next|prev [settings] [--output NAME]
  glyphfall pause|resume|toggle|stop
  glyphfall status [--json]
  glyphfall capture [--from OLD] --to NEW --dir DIR [settings]
            [--size 1920x1080] [--times 0,1,2.5,5 | --seconds 5.7]
            [--old-cols N] [--old-mono] [--old-time SEC] [--bench]
Settings
  --transition fall|wipe|none   --direction left-to-right|right-to-left
  --duration-ms 5000            --start-cols 80    --cols auto|N (8..1024)
  --fit cover|contain           --mono | --color   --spaces | --no-spaces
  --mouse-ripple | --no-mouse-ripple (default off)
  --ripple-radius 0.14 (0.04..0.45)  --ripple-strength 0.035 (0.005..0.12)
  --max-cols 200 (8..1024, Auto only)
  --fps 60 (1..240)             --seed 42
Use absolute or relative local paths. Quote paths containing spaces.
)";
            return 0;
        }
        if (args[0] == "--version") {
            std::cout << "glyphfall " GF_VERSION "\n";
            return 0;
        }
        Options o(args);
        auto root = resourceRoot();
        if (o.command == "capture")
            return capture(o, root);
        if (o.command == "daemon")
            return gf::daemon(o, root);
        return client(o);
    } catch (const std::invalid_argument& e) {
        std::cerr << "glyphfall: " << e.what() << ". See --help\n";
        return 2;
    } catch (const std::exception& e) {
        std::cerr << "glyphfall: " << e.what() << "\n";
        return 1;
    }
}
