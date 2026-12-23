// SPDX-License-Identifier: GPL-3.0-or-later
// Pure namespace fixture, no OS connections. Native Windows uses the exact
// original hash type. A Linux GNU host with -fshort-wchar exercises the real
// shim with 16-bit code units and std::u16string as its owning-string oracle.
#include <algorithm>
#include <cstdint>
#include <functional>
#include <iostream>
#include <string>
#include <vector>
extern "C" std::uint64_t gf_test_home_tag(const wchar_t*, std::size_t) noexcept;
int main() {
    static_assert(sizeof(wchar_t) == 2);
    std::vector<std::u16string> paths = {
        u"C:\\Glyphfall", u"C:/Glyphfall", u"C:\\Glyphfall\\", u"C:\\テスト\\夜",
        u"C:\\e\u0301", u"C:\\\u00e9", u"C:\\\U0001f334", u"D:/", u"\\\\host\\share\\QA"
    };
    std::u16string raw = u"C:\\folder-";
    for (unsigned i = 0; i != 512; ++i) {
        raw.push_back(static_cast<char16_t>(1 + i * 293 % 65534));
        paths.push_back(raw);  // Includes surrogate code units, no embedded NUL.
    }
    std::size_t checked = 0;
    for (const auto& path : paths) {
        std::vector<wchar_t> w(path.begin(), path.end());
        w.push_back(0);
#ifdef _WIN32
        const auto expected = std::hash<std::wstring>{}(w.data());
#else
        const auto expected = std::hash<std::u16string>{}(path);
#endif
        if (gf_test_home_tag(w.data(), path.size()) != expected)
            return 1;
        ++checked;
    }
    std::cout << "PASS " << checked << " UTF-16 owning-string/string-view tag comparisons\n";
}
