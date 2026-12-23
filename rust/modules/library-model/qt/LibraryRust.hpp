// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <QString>
#include <QStringList>
#include <QRectF>
#include <atomic>
#include <cstdint>
#include <memory>
#include <stdexcept>

extern "C" std::uint8_t* gf_library_scan(const std::uint8_t*, std::size_t, int, int (*)(void*),
                                         void*, std::size_t*);
extern "C" void gf_library_scan_free(std::uint8_t*, std::size_t);
extern "C" void gf_library_viewport(int*, int*, int);
extern "C" int gf_library_next(int,int,int,int,int,int (*)(void*,int),void*);
extern "C" void gf_library_crop(int,int,double,double*);

namespace gf_library_rust {
template<class Scan>
inline Scan scan(const QString& folder, const std::shared_ptr<std::atomic_bool>& cancel, bool browse) {
    auto path=folder.toUtf8();
    auto isCancelled=[](void* flag) noexcept -> int {return static_cast<std::atomic_bool*>(flag)->load();};
    std::size_t len=0;
    auto data=gf_library_scan(reinterpret_cast<const std::uint8_t*>(path.data()),path.size(),browse,
                              +isCancelled,cancel.get(),&len);
    auto drop=[len](std::uint8_t* p){gf_library_scan_free(p,len);};
    const std::unique_ptr<std::uint8_t,decltype(drop)> guard(data,drop);
    constexpr auto error="Cannot read this folder. Check its location and permissions.";
    try {
        if (!data || len<17) throw std::runtime_error(error);
        auto current=data+1;
        auto end=data+len;
        auto word=[&]() -> std::uint64_t {
            if (end-current < 8) throw std::runtime_error(error);
            std::uint64_t v=0;
            for (unsigned i=0;i<8;++i) v|=std::uint64_t(*current++)<<(i*8);
            return v;
        };
        auto list=[&]() -> QStringList {
            QStringList r;
            auto n=word();
            if (n>std::uint64_t((end-current)/8)) throw std::runtime_error(error);
            while(n--) {
                const auto width=word();
                if (width>std::uint64_t(end-current)) throw std::runtime_error(error);
                // Decode raw POSIX path bytes with the exact original Qt conversion.
                r.push_back(QString::fromUtf8(reinterpret_cast<const char*>(current),qsizetype(width)));
                current+=width;
            }
            return r;
        };
        auto dirs=list();
        auto files=list();
        if (current!=end || data[0]>1) throw std::runtime_error(error);
        if (!data[0]) dirs.sort(Qt::CaseInsensitive);
        return Scan{std::move(dirs),std::move(files),data[0]?QString(error):QString{}};
    } catch (const std::exception&) {
        return Scan{{},{},error};
    }
}
template<class Cached>
int next(int dirs,int first,int last,int count,bool decoding,Cached cached) {
    const auto check=[](void* p,int row) noexcept -> int {
        try {return (*static_cast<Cached*>(p))(row);}
        catch (...) { return true; }
    };
    return gf_library_next(dirs,first,last,count,decoding,+check,&cached);
}
inline QRectF crop(int w,int h,double sar) {
    double out[4];
    gf_library_crop(w,h,sar,out);
    return QRectF(out[0],out[1],out[2],out[3]);
}
} // namespace gf_library_rust
