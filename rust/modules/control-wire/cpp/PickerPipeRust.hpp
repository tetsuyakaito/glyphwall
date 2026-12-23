// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "glyphfall_picker_pipe.h"
#include <glyphfall/control.hpp>
#include <exception>
#include <stdexcept>
#include <system_error>

namespace gf {
inline Json pickerRequest(const Args& args, uint32_t timeout) {
    struct State {
        Json data;
        std::exception_ptr error;
        bool received = false;
    } result;
    std::vector<GlyphfallPipeBytes> argv;
    argv.reserve(args.size());
    for (const auto& a : args)
        argv.push_back({reinterpret_cast<const unsigned char*>(a.data()), a.size()});
    auto receive = [](void* ctx, uint32_t kind, uint32_t code, GlyphfallPipeBytes bytes) noexcept {
        auto& state = *static_cast<State*>(ctx);
        state.received = true;
        try {
            const auto data = reinterpret_cast<const char*>(bytes.ptr);
            if (kind == GLYPHFALL_PIPE_JSON)
                state.data = Json::parse(data, data + bytes.len);
            else if (kind == GLYPHFALL_PIPE_SYSTEM)
                throw std::system_error(int(code), std::system_category(), std::string(data, bytes.len));
            else if (kind == GLYPHFALL_PIPE_MESSAGE)
                throw std::runtime_error(std::string(data, bytes.len));
            else
                throw std::runtime_error("Invalid Glyphfall pipe response");
        } catch (...) {
            state.error = std::current_exception();
        }
    };
    auto status = glyphfall_picker_windows_request(argv.size(), argv.data(), timeout, &result, receive);
    if (status == GLYPHFALL_PIPE_BAD_ARGS)
        throw std::invalid_argument("Invalid Glyphfall pipe request arguments");
    if (status != GLYPHFALL_PIPE_OK || !result.received)
        throw std::runtime_error("Glyphfall pipe worker failed");
    if (result.error)
        std::rethrow_exception(result.error);
    return std::move(result.data);
}
} // namespace gf
