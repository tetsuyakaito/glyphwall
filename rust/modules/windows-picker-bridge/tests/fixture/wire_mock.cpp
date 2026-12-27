// SPDX-License-Identifier: GPL-3.0-or-later
#include "glyphfall_picker_pipe.h"

#include <chrono>
#include <cstring>
#include <string_view>
#include <thread>

extern "C" int32_t glyphfall_picker_windows_request(size_t argc, const GlyphfallPipeBytes* argv,
  uint32_t timeout, void* ctx, GlyphfallPipeReceive reply) {
    const auto arg = [](const GlyphfallPipeBytes& bytes) {
        return std::string_view(reinterpret_cast<const char*>(bytes.ptr), bytes.len);
    };
    if (!argc) return GLYPHFALL_PIPE_BAD_ARGS;
    const auto command = arg(argv[0]);
    if (timeout != (command == "status" ? 1500u : 8000u))
        return GLYPHFALL_PIPE_BAD_ARGS;
    uint32_t kind = GLYPHFALL_PIPE_SYSTEM, code = 2;
    const char* text = "Connect to Glyphfall daemon";
    if (command == "set") {
        if (argc != 2 || arg(argv[1]) != "C:/壁紙/雪 🚀.png")
            return GLYPHFALL_PIPE_BAD_ARGS;
        kind = GLYPHFALL_PIPE_JSON;
        code = 0;
        text = R"({"ok":true})";
    } else if (command == "pause") {
        code = 5;
    } else if (command == "next") {
        code = 1460;
        text = "Daemon timed out";
    } else if (command == "prev") {
        std::this_thread::sleep_for(std::chrono::milliseconds(50));
    } else if (command != "status") {
        return GLYPHFALL_PIPE_BAD_ARGS;
    }
    reply(ctx, kind, code, {reinterpret_cast<const unsigned char*>(text), std::strlen(text)});
    return GLYPHFALL_PIPE_OK;
}
