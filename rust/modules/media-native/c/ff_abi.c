// SPDX-License-Identifier: GPL-3.0-or-later
// Bindings for C library layout and callbacks only. Rust owns AVFrame/session lifetimes,
// send/receive/drain control, playback cadence, and frame post-processing.
#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/stat.h>
#ifdef _WIN32
#include <io.h>
#include <wchar.h>
typedef wchar_t NativePathUnit;
#else
#include <unistd.h>
typedef char NativePathUnit;
#endif
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/display.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <libswscale/swscale.h>

typedef struct {
    int fd;
    int64_t size;
    AVIOContext* io;
    AVFormatContext* fmt;
    AVCodecContext* codec;
    AVPacket* packet;
    AVStream* stream;
    struct SwsContext* sws;
    int (*cancel)(void*);
    void* opaque;
} Native;

typedef struct { double tick, rate; int64_t duration, start; } Timing;
typedef struct { int32_t width, height, premul; double sar; const uint8_t *frame_matrix,*stream_matrix; size_t frame_bytes,stream_bytes; } PixelInfo;

static int interrupted(void* p) {
    Native* n=p; return n->cancel && n->cancel(n->opaque);
}
static int read_bytes(void* p,uint8_t* dest,int length) {
    Native* n=p;
    if(interrupted(n)) return AVERROR_EXIT;
#ifdef _WIN32
    int count=_read(n->fd,dest,(unsigned)length);
#else
    ssize_t count=read(n->fd,dest,(size_t)length);
#endif
    return count<0?AVERROR(errno):count==0?AVERROR_EOF:(int)count;
}
static int64_t seek(void* p,int64_t offset,int flags) {
    Native* n=p;
    if(flags==AVSEEK_SIZE) return n->size;
#ifdef _WIN32
    int64_t result=_lseeki64(n->fd,offset,flags&~AVSEEK_FORCE);
#else
    off_t result=lseek(n->fd,offset,flags&~AVSEEK_FORCE);
#endif
    return result<0?AVERROR(errno):result;
}
static int deny_secondary(AVFormatContext* fmt,AVIOContext** io,const char* url,int flags,AVDictionary** opts) {
    (void)fmt;(void)io;(void)url;(void)flags;(void)opts;return AVERROR(EPERM);
}

void gf_native_free(Native* n) {
    if(!n)return;
#if LIBSWSCALE_VERSION_MAJOR >= 10
    sws_free_context(&n->sws);
#else
    sws_freeContext(n->sws);
#endif
    av_packet_free(&n->packet);
    avcodec_free_context(&n->codec);
    avformat_close_input(&n->fmt);
    if(n->io){av_freep(&n->io->buffer);avio_context_free(&n->io);}
    if(n->fd>=0){
#ifdef _WIN32
        _close(n->fd);
#else
        close(n->fd);
#endif
    }
    av_free(n);
}

#ifdef GF_D3D11
#include "d3d11.inc"
#endif
int gf_native_open(Native** out,const NativePathUnit* path,int(*stop)(void*),void* opaque,const char** step,int hardware) {
    *out=av_mallocz(sizeof(Native));
    Native* n=*out;
    *step="Allocate media state";
    if(!n)return AVERROR(ENOMEM);
    n->fd=-1;n->cancel=stop;n->opaque=opaque;
#ifdef _WIN32
    struct _stat64 st;
    *step="Expected a regular local file";
    if(_wstat64(path,&st)<0||(st.st_mode&_S_IFMT)!=_S_IFREG)return AVERROR(EINVAL);
    *step="Cannot open regular media file";
    n->fd=_wopen(path,_O_RDONLY|_O_BINARY|_O_NOINHERIT);
    if(n->fd<0)return AVERROR(errno);
    if(_fstat64(n->fd,&st)<0||(st.st_mode&_S_IFMT)!=_S_IFREG)return AVERROR(EINVAL);
#else
    struct stat st;
    *step="Expected a regular local file";
    if(stat(path,&st)<0||!S_ISREG(st.st_mode))return AVERROR(EINVAL);
    *step="Open media";
    n->fd=open(path,O_RDONLY|O_CLOEXEC|O_NONBLOCK);
    if(n->fd<0)return AVERROR(errno);
    *step="Invalid media file";
    if(fstat(n->fd,&st)<0||!S_ISREG(st.st_mode))return AVERROR(EINVAL);
#endif
    n->size=st.st_size;
    *step="Allocate media state";
    n->fmt=avformat_alloc_context();
    if(!n->fmt)return AVERROR(ENOMEM);
    n->packet=av_packet_alloc();
    if(!n->packet)return AVERROR(ENOMEM);
    const int cap=65536;
    uint8_t* buf=av_malloc(cap);
    if(!buf)return AVERROR(ENOMEM);
    n->io=avio_alloc_context(buf,cap,0,n,read_bytes,NULL,seek);
    if(!n->io){av_free(buf);return AVERROR(ENOMEM);}
    n->fmt->pb=n->io;
    n->fmt->flags|=AVFMT_FLAG_CUSTOM_IO;
    n->fmt->interrupt_callback=(AVIOInterruptCB){interrupted,n};
    n->fmt->io_open=deny_secondary;
    *step="Limit media formats";
    int r=av_opt_set(n->fmt,"format_whitelist","png_pipe,jpeg_pipe,webp_pipe,mov,mp4,m4a,3gp,3g2,mj2,matroska,webm",0);
    if(r<0)return r;
    if(interrupted(n)){*step="Playback stopped";return AVERROR_EXIT;}
    *step="Open media container";
    if((r=avformat_open_input(&n->fmt,NULL,NULL,NULL))<0)return r;
    *step="Probe media streams";
    if((r=avformat_find_stream_info(n->fmt,NULL))<0)return r;
    const AVCodec* decoder=NULL;
    *step="Find supported video stream";
    int index=av_find_best_stream(n->fmt,AVMEDIA_TYPE_VIDEO,-1,-1,&decoder,0);
    if(index<0)return index;
    n->stream=n->fmt->streams[index];
    *step="No video stream beyond cover art";
    if(n->stream->disposition&AV_DISPOSITION_ATTACHED_PIC)return AVERROR_INVALIDDATA;
    for(unsigned i=0;i<n->fmt->nb_streams;++i)if(n->fmt->streams[i]!=n->stream)n->fmt->streams[i]->discard=AVDISCARD_ALL;
    *step="Allocate codec";
    n->codec=avcodec_alloc_context3(decoder);
    if(!n->codec)return AVERROR(ENOMEM);
    *step="Read codec parameters";
    if((r=avcodec_parameters_to_context(n->codec,n->stream->codecpar))<0)return r;
    n->codec->pkt_timebase=n->stream->time_base;
    n->codec->thread_count=2;
#ifdef _WIN32
    /* Avoid an extra in-flight decoded picture for ordinary HD/QHD AVC.
       Single-slice streams can decode serially here. Keep frame parallelism
       for higher rates, larger frames and unknown or costlier formats. */
    if(decoder->id==AV_CODEC_ID_H264 && (decoder->capabilities&AV_CODEC_CAP_SLICE_THREADS)
       && n->codec->pix_fmt==AV_PIX_FMT_YUV420P
       && n->codec->width>=1920 && n->codec->width<=2560
       && n->codec->height>=1080 && n->codec->height<=1440){
        AVRational rate=av_guess_frame_rate(n->fmt,n->stream,NULL);
        if(rate.num>0 && rate.den>0 && rate.num<=30LL*rate.den)
            n->codec->thread_type=FF_THREAD_SLICE;
    }
#endif
    n->codec->max_pixels=4096LL*8192;
    n->codec->err_recognition=AV_EF_EXPLODE|AV_EF_CRCCHECK;
    if(hardware){
#ifdef GF_D3D11
        *step="Create D3D11 video decoder";
        if((r=configure_d3d11(n->codec,decoder))<0)return r;
#else
        return AVERROR(ENOSYS);
#endif
    }
    *step="Open video decoder";
    return avcodec_open2(n->codec,decoder,NULL);
}

Timing gf_native_timing(Native* n) {
    return (Timing){av_q2d(n->stream->time_base),av_q2d(av_guess_frame_rate(n->fmt,n->stream,NULL)),n->stream->duration,n->stream->start_time};
}
int gf_native_receive(Native* n,AVFrame* f){return avcodec_receive_frame(n->codec,f);}
int gf_native_send(Native* n,int drain){return avcodec_send_packet(n->codec,drain?NULL:n->packet);}
int gf_native_read(Native* n){return av_read_frame(n->fmt,n->packet);}
int gf_native_packet_wanted(Native* n){return n->packet->stream_index==n->stream->index;}
void gf_native_packet_clear(Native* n){av_packet_unref(n->packet);}
int gf_native_seek(Native* n,int64_t start){return av_seek_frame(n->fmt,n->stream->index,start,AVSEEK_FLAG_BACKWARD);}
void gf_native_flush(Native* n){avcodec_flush_buffers(n->codec);}
int gf_native_eof(void){return AVERROR_EOF;}
int gf_native_again(void){return AVERROR(EAGAIN);}
int gf_native_damaged(const AVFrame* f){return (f->flags&AV_FRAME_FLAG_CORRUPT)||f->decode_error_flags;}
int64_t gf_native_frame_ts(const AVFrame* f){return f->best_effort_timestamp;}
int64_t gf_native_frame_duration(const AVFrame* f){return f->duration;}
PixelInfo gf_native_pixels(Native* n,AVFrame* f) {
    AVRational sar=av_guess_sample_aspect_ratio(n->fmt,n->stream,f);
    PixelInfo p={.width=f->width,.height=f->height,.premul=0,.sar=1.};
    if(sar.num>0&&sar.den>0)p.sar=av_q2d(sar);
#if LIBAVUTIL_VERSION_MAJOR >= 61
    p.premul=f->alpha_mode==AVALPHA_MODE_PREMULTIPLIED;
#endif
    const AVFrameSideData* frame=av_frame_get_side_data(f,AV_FRAME_DATA_DISPLAYMATRIX);
    const AVPacketSideData* stream=av_packet_side_data_get(n->stream->codecpar->coded_side_data,n->stream->codecpar->nb_coded_side_data,AV_PKT_DATA_DISPLAYMATRIX);
    if(frame){p.frame_matrix=frame->data;p.frame_bytes=frame->size;}
    if(stream){p.stream_matrix=stream->data;p.stream_bytes=stream->size;}
    return p;
}
static int coefficients(enum AVColorSpace s) {
    switch(s){
    case AVCOL_SPC_BT709:return SWS_CS_ITU709;
    case AVCOL_SPC_FCC:return SWS_CS_FCC;
    case AVCOL_SPC_SMPTE240M:return SWS_CS_SMPTE240M;
    case AVCOL_SPC_BT2020_NCL:case AVCOL_SPC_BT2020_CL:return SWS_CS_BT2020;
    default:return SWS_CS_ITU601;
    }
}
static enum AVPixelFormat planar(enum AVPixelFormat f){
    switch(f){
    case AV_PIX_FMT_YUVJ420P:return AV_PIX_FMT_YUV420P;
    case AV_PIX_FMT_YUVJ422P:return AV_PIX_FMT_YUV422P;
    case AV_PIX_FMT_YUVJ444P:return AV_PIX_FMT_YUV444P;
    case AV_PIX_FMT_YUVJ440P:return AV_PIX_FMT_YUV440P;
    case AV_PIX_FMT_YUVJ411P:return AV_PIX_FMT_YUV411P;
    default:return f;
    }
}
int gf_native_convert(Native* n,const AVFrame* f,uint8_t* out,const char** step) {
    enum AVPixelFormat fmt=planar(f->format);
    *step="Unsupported pixel format";
    n->sws=sws_getCachedContext(n->sws,f->width,f->height,fmt,f->width,f->height,AV_PIX_FMT_RGBA,SWS_BILINEAR,NULL,NULL,NULL);
    if(!n->sws)return AVERROR(EINVAL);
    const AVPixFmtDescriptor* desc=av_pix_fmt_desc_get(fmt);
    if(!desc)return AVERROR(EINVAL);
    if(!(desc->flags&AV_PIX_FMT_FLAG_RGB)){
        enum AVColorSpace matrix=f->colorspace;
        if(matrix==AVCOL_SPC_UNSPECIFIED)matrix=n->stream->codecpar->color_space;
        enum AVColorRange range=f->color_range;
        if(range==AVCOL_RANGE_UNSPECIFIED)range=n->stream->codecpar->color_range;
        if(fmt!=f->format)range=AVCOL_RANGE_JPEG;
        const int* table=sws_getCoefficients(coefficients(matrix));
        *step="Set color conversion";
        int r=sws_setColorspaceDetails(n->sws,table,range==AVCOL_RANGE_JPEG,table,1,0,65536,65536);
        if(r<0)return r;
    }
    uint8_t* dst[4]={out};
    int stride[4]={4*f->width};
    *step="Incomplete color conversion";
    return sws_scale(n->sws,(const uint8_t*const*)f->data,f->linesize,0,f->height,dst,stride)==f->height?0:AVERROR_INVALIDDATA;
}
int gf_native_padding(void){return AV_INPUT_BUFFER_PADDING_SIZE;}
#ifdef GF_D3D11
#include "bridge.inc"
#endif
