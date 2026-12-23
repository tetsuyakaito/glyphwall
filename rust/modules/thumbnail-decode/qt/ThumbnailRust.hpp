// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <QImage>
#include <QPainter>
#include <QString>
#include <algorithm>
#include <cstdint>
#include <memory>
#include <exception>

extern "C" {
struct GfThumbnailView {
    const void* owner;
    const std::uint8_t* rgba;
    std::size_t len;
    int width;
    int height;
    double sar;
};
int gf_thumbnail_decode(const std::uint8_t*,std::size_t,GfThumbnailView*);
void gf_thumbnail_release(const void*);
}

namespace gf_thumbnail_rust {
inline QRectF cropNative(int width,int height,double sar) {
    const double w=std::min<double>(width,2*height/sar);
    const double h=std::min<double>(height,width*sar/2);
    return QRectF((width-w)/2,(height-h)/2,w,h);
}
template<class Crop>
inline QImage makeThumbnail(const QString& path,Crop crop) try {
    const auto bytes=path.toUtf8();
    GfThumbnailView frame{};
    if (!gf_thumbnail_decode(reinterpret_cast<const std::uint8_t*>(bytes.data()),bytes.size(),&frame))
        return {};
    const std::unique_ptr<const void,decltype(&gf_thumbnail_release)> hold(frame.owner,&gf_thumbnail_release);
    // Borrow straight, top-down RGBA until painting finishes. The Qt-owned
    // output has the same premultiplied format and painter as upstream.
    QImage pixels(frame.rgba,frame.width,frame.height,QImage::Format_RGBA8888);
    QImage thumb(240,120,QImage::Format_ARGB32_Premultiplied);
    QPainter painter(&thumb);
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.setCompositionMode(QPainter::CompositionMode_Source);
    painter.drawImage(thumb.rect(),pixels,crop(frame.width,frame.height,frame.sar));
    return thumb;
} catch (const std::exception&) {
    return {};
}
} // namespace gf_thumbnail_rust
