// SPDX-License-Identifier: GPL-3.0-or-later
// Included only by the opt-in Windows build. Reject software negotiation:
// a CPU AVFrame must never reach a texture consumer.
#include <libavutil/hwcontext.h>

static enum AVPixelFormat choose_d3d11(AVCodecContext* codec, const enum AVPixelFormat* formats) {
    (void)codec;
    for(; *formats!=AV_PIX_FMT_NONE; ++formats)
        if(*formats==AV_PIX_FMT_D3D11)return *formats;
    return AV_PIX_FMT_NONE;
}

static int configure_d3d11(AVCodecContext* codec,const AVCodec* decoder) {
    if(decoder->id!=AV_CODEC_ID_H264 || codec->pix_fmt!=AV_PIX_FMT_YUV420P ||
       codec->width<=0 || codec->height<=0 || (codec->width|codec->height)&1)
        return AVERROR(ENOSYS);
    for(int i=0;;++i){
        const AVCodecHWConfig* cfg=avcodec_get_hw_config(decoder,i);
        if(!cfg)return AVERROR(ENOSYS);
        if(cfg->device_type==AV_HWDEVICE_TYPE_D3D11VA && cfg->pix_fmt==AV_PIX_FMT_D3D11 &&
           (cfg->methods&AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX))break;
    }
    int r=av_hwdevice_ctx_create(&codec->hw_device_ctx,AV_HWDEVICE_TYPE_D3D11VA,NULL,NULL,0);
    if(r<0)return r;
    codec->thread_count=1;
    codec->get_format=choose_d3d11;
    return 0;
}

int gf_surface_info(const AVFrame* f,int* width,int* height) {
    if(f->format!=AV_PIX_FMT_D3D11 || !f->hw_frames_ctx || !f->data[0] ||
       f->width<=0 || f->height<=0 || ((f->width|f->height)&1))return AVERROR_INVALIDDATA;
    const AVHWFramesContext* ctx=(const AVHWFramesContext*)f->hw_frames_ctx->data;
    if(ctx->sw_format!=AV_PIX_FMT_NV12)return AVERROR(ENOSYS);
    *width=f->width;
    *height=f->height;
    return 0;
}

// Explicit diagnostic only. Compare visible samples, excluding driver row padding.
int gf_surface_compare(const AVFrame* gpu,const AVFrame* cpu) {
    int w,h;
    int r=gf_surface_info(gpu,&w,&h);
    if(r<0)return r;
    if(cpu->format!=AV_PIX_FMT_YUV420P || cpu->width!=w || cpu->height!=h)
        return AVERROR_INVALIDDATA;
    AVFrame* copy=av_frame_alloc();
    if(!copy)return AVERROR(ENOMEM);
    r=av_hwframe_transfer_data(copy,gpu,0);
    if(r<0)goto done;
    r=AVERROR_INVALIDDATA;
    if(copy->format!=AV_PIX_FMT_NV12 || copy->width<w || copy->height<h)goto done;
    for(int y=0;y<h;++y)
        if(memcmp(copy->data[0]+(ptrdiff_t)y*copy->linesize[0],
                  cpu->data[0]+(ptrdiff_t)y*cpu->linesize[0],w))goto done;
    for(int y=0;y<h/2;++y){
        const uint8_t* uv=copy->data[1]+(ptrdiff_t)y*copy->linesize[1];
        for(int k=0;k<2;++k){
            const uint8_t* plane=cpu->data[k+1]+(ptrdiff_t)y*cpu->linesize[k+1];
            for(int x=0;x<w/2;++x)if(uv[2*x+k]!=plane[x])goto done;
        }
    }
    r=0;
done:
    av_frame_free(&copy);
    return r;
}
