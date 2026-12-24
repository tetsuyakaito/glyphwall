// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <glyphfall/app.hpp>
#include <QVariant>
#include <cstdint>
#include <memory>
#include <set>
#include <stdexcept>

extern "C" std::uint8_t* gf_picker_settings_request(const std::uint8_t*, std::size_t, std::size_t*);
extern "C" void gf_picker_settings_free(std::uint8_t*, std::size_t);

namespace gf_picker_rust {
inline gf::Json request(const gf::Json& data) {
    const auto input = data.dump();
    std::size_t len = 0;
    auto raw = gf_picker_settings_request(reinterpret_cast<const std::uint8_t*>(input.data()),
                                         input.size(), &len);
    auto cleanup = [len](std::uint8_t* p) { gf_picker_settings_free(p, len); };
    const std::unique_ptr<std::uint8_t, decltype(cleanup)> output(raw, cleanup);
    if (!output)
        throw std::runtime_error("Rust picker settings failed");
    auto reply = gf::Json::parse(raw, raw + len);
    if (reply.contains("error"))
        throw std::runtime_error(reply.at("error").get<std::string>());
    return reply;
}
inline gf::Json fields(const gf::Json& config) {
    return request({{"op", "fields"}, {"config", config}}).at("fields");
}
inline gf::Json edit(const gf::Json& config, const QString& key, const QVariant& value) {
    return request({{"op", "edit"}, {"config", config}, {"key", key.toStdString()},
                    {"text", value.toString().toStdString()}, {"flag", value.toBool()}});
}
inline gf::Args argsWithSettings(gf::Args args, const QString& output, const gf::Json& config,
                                 bool supportsMax, const std::set<std::string>* only = nullptr) {
    return request({{"op", "args"}, {"config", config}, {"args", std::move(args)},
                    {"output", output.toStdString()}, {"supportsMax", supportsMax},
                    {"only", only ? gf::Json(*only) : gf::Json(nullptr)}})
        .at("args").get<gf::Args>();
}
} // namespace gf_picker_rust
