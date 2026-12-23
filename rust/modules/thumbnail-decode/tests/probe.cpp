// SPDX-License-Identifier: GPL-3.0-or-later
#include "ThumbnailRust.hpp"
#ifdef GF_THUMBNAIL_NATIVE_CROP
constexpr auto testedCrop = gf_thumbnail_rust::cropNative;
#else
#include "LibraryRust.hpp"
constexpr auto testedCrop = gf_library_rust::crop;
#endif
#include <glyphfall/media.hpp>
#include <iostream>
#include <cstring>
#include "original-thumbnail.inc"
int main(int argc,char** argv) {
    std::size_t verifiedBytes=0, decoded=0, invalid=0, hasAlpha=0;
    for(int i=1;i<argc;++i) {
        auto path=QString::fromUtf8(argv[i]);
        auto a=makeThumbnail(path);
        auto b=gf_thumbnail_rust::makeThumbnail(path,testedCrop);
        if(a.isNull()!=b.isNull() || a.size()!=b.size() || a.format()!=b.format() ||
           a.sizeInBytes()!=b.sizeInBytes() ||
           (!a.isNull() && std::memcmp(a.constBits(),b.constBits(),a.sizeInBytes()))) {
            std::cerr << "Mismatch: "<< path.toStdString()<<"\n"; return 1;
        }
        if(a.isNull()) {
            ++invalid;
            std::cout << "reject: " << path.toStdString() << '\n';
        } else {
            if(a.size()!=QSize(240,120) || a.format()!=QImage::Format_ARGB32_Premultiplied)
                return 2;
            ++decoded;
            verifiedBytes+=a.sizeInBytes();
            bool blend=false;
            for(int y=0;y<a.height();++y) for(int x=0;x<a.width();++x) {
                auto px=a.pixel(x,y);
                const auto alpha=qAlpha(px);
                if(alpha>0&&alpha<255) blend=true;
            }
            hasAlpha+=blend;
            std::cout << "match: " << path.toStdString() << " alpha=" << blend << '\n';
        }
    }
    if(decoded<8 || invalid<4 || hasAlpha<1) return 3;
    std::cout << "PASS: "<<decoded<<" exact thumbnails ("<<verifiedBytes
              <<" RGBA bytes), "<<hasAlpha<<" with partial alpha, "<<invalid<<" identical null outputs.\n";
}
