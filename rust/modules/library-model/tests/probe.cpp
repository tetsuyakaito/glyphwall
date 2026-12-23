// SPDX-License-Identifier: GPL-3.0-or-later
#include "LibraryRust.hpp"
#include <glyphfall/app.hpp>
#include <algorithm>
#include <bit>
#include <iostream>
#include "oracle.inc"
gf::Json encode(const Scan& s) {
    auto toJson=[](const QStringList& ls) {
        gf::Json out=gf::Json::array();
        for (const auto& p : ls) out.push_back(p.toStdString());
        return out;
    };
    return {{"folders",toJson(s.folders)},{"files",toJson(s.files)},{"error",s.error.toStdString()}};
}
int main() {
    using gf::Json;
    std::string line;
    while (std::getline(std::cin,line)) {
        auto x=Json::parse(line);
        auto op=x.at("op").get<std::string>();
        if (op=="scan") {
            auto path=QString::fromStdString(x.at("path").get<std::string>());
            auto cancel=std::make_shared<std::atomic_bool>(x.at("cancel").get<bool>());
            auto browse=x.at("browse").get<bool>();
            std::cout<<Json::array({encode(scanFolder(path,cancel,browse)),
                encode(gf_library_rust::scan<Scan>(path,cancel,browse))}).dump()<<'\n';
        } else if (op=="thumb") {
            auto [first,last,dirs,count,busy]=x.at("v").get<std::array<int,5>>();
            auto entries=x.at("cached").get<std::vector<int>>();
            auto cached=[&](int row) {return std::find(entries.begin(),entries.end(),row)!=entries.end();};
            auto [of,ol]=baselineViewport(first,last,count);
            int original=-1;
            std::vector<int> oldVisited, newVisited;
            if (!busy) for (int row=std::max(dirs,of); row<=ol&&row<count; ++row) {
                oldVisited.push_back(row);
                if (!cached(row)) {original=row; break;}
            }
            gf_library_viewport(&first,&last,count);
            auto r=gf_library_rust::next(dirs,first,last,count,busy,[&](int row) {
                newVisited.push_back(row); return cached(row);
            });
            std::cout<<Json::array({Json::array({of,ol,original,oldVisited}),
                                    Json::array({first,last,r,newVisited})}).dump()<<'\n';
        } else if (op=="crop") {
            auto [w,h]=x.at("size").get<std::array<int,2>>();
            auto sar=std::bit_cast<double>(x.at("sar").get<std::uint64_t>());
            auto bits=[](QRectF r) {return Json::array({
                std::bit_cast<std::uint64_t>(r.x()),std::bit_cast<std::uint64_t>(r.y()),
                std::bit_cast<std::uint64_t>(r.width()),std::bit_cast<std::uint64_t>(r.height())});};
            std::cout<<Json::array({bits(baselineCrop(w,h,sar)),bits(gf_library_rust::crop(w,h,sar))}).dump()<<'\n';
        }
    }
}
