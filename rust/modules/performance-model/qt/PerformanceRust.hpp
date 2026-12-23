// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <glyphfall/control.hpp>
#include <QByteArray>
#include <QJsonDocument>
#include <QVariantMap>
#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <stdexcept>

// Synchronous, borrowed read-only view over nlohmann nodes. These accessors
// contain no settings keys, defaults or policy decisions and do not allocate.
namespace gf_performance {
using N = const void*;
struct Bytes {
    const unsigned char* data;
    std::size_t size;
};
struct Output {
    unsigned char* data;
    std::size_t size;
};
struct View {
    std::uint32_t (*kind)(N);
    N (*field)(N, const unsigned char*, std::size_t);
    N (*at)(N, std::size_t);
    std::size_t (*len)(N);
    std::int64_t (*integer)(N);
    Bytes (*string)(N);
};
extern "C" int gf_performance_resolve_v1(const View*, N, std::uint32_t, Output*);
extern "C" void gf_performance_release_v1(Output);
inline const gf::Json& j(N n) noexcept {
    return *static_cast<const gf::Json*>(n);
}
inline const View view{
    [](N n) noexcept -> std::uint32_t {
        const auto& x = j(n);
        if (x.is_null())
            return 0;
        if (x.is_boolean())
            return x.get<bool>() ? 2 : 1;
        if (x.is_number_integer())
            return 3;
        if (x.is_number_float())
            return 4;
        if (x.is_string())
            return 5;
        if (x.is_array())
            return 6;
        if (x.is_object())
            return 7;
        return 8;
    },
    [](N n, const unsigned char* s, std::size_t size) noexcept -> N {
        const auto& m = j(n).get_ref<const gf::Json::object_t&>();
        auto it = m.find(std::string_view(reinterpret_cast<const char*>(s), size));
        return it == m.end() ? nullptr : &it->second;
    },
    [](N n, std::size_t ix) noexcept -> N { return &j(n).get_ref<const gf::Json::array_t&>()[ix]; },
    [](N n) noexcept -> std::size_t { return j(n).size(); },
    [](N n) noexcept -> std::int64_t {
        const auto& x = j(n);
        if (x.is_number_unsigned())
            return static_cast<std::int64_t>(std::min(x.get<std::uint64_t>(), std::uint64_t(INT64_MAX)));
        return x.get<std::int64_t>();
    },
    [](N n) noexcept -> Bytes {
        const auto& s = j(n).get_ref<const gf::Json::string_t&>();
        return {reinterpret_cast<const unsigned char*>(s.data()), s.size()};
    }};
inline QByteArray request(const gf::Json& node, bool merge) {
    Output out{};
    const auto rc = gf_performance_resolve_v1(&view, &node, merge ? 1u : 0u, &out);
    struct Release {
        Output& o;
        ~Release() { gf_performance_release_v1(o); }
    } release{out};
    if (rc < 0 || out.size > std::size_t(std::numeric_limits<qsizetype>::max()))
        throw std::runtime_error("Invalid performance settings backend response.");
    QByteArray result(reinterpret_cast<const char*>(out.data), qsizetype(out.size));
    if (rc != 0)
        throw std::runtime_error(result.toStdString());
    return result;
}
inline QVariantMap fields(const QByteArray& bytes = {}) {
    // Upstream syntax/encoding errors stay exact. Only apply the Rust-computed
    // missing-default patch, leaving every unknown field and raw type intact.
    auto obj = bytes.isEmpty() ? gf::Json::object() : gf::Json::parse(bytes.toStdString());
    auto missing = request(obj, true);
    obj.update(gf::Json::parse(missing.toStdString()));
    return QJsonDocument::fromJson(QByteArray::fromStdString(obj.dump())).toVariant().toMap();
}
inline void validate(const QByteArray& bytes) {
    request(gf::Json::parse(bytes.toStdString()), false);
}
} // namespace gf_performance
