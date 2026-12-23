// SPDX-License-Identifier: GPL-3.0-or-later
// Compiled only for the private Windows GNU QA feature. C++ defines the
// numeric tag using its own library; Rust's DefaultHasher is not compatible.
#include <cstddef>
#include <cstdint>
#include <functional>
#include <string_view>
static_assert(sizeof(wchar_t) == 2 && sizeof(std::size_t) == 8);
extern "C" std::uint64_t gf_test_home_tag(const wchar_t* units, std::size_t count) noexcept {
    // The corresponding basic_string and basic_string_view hashes must agree.
    return std::hash<std::wstring_view>{}(std::wstring_view(units, count));
}
