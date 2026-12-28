// SPDX-License-Identifier: GPL-3.0-or-later
// Device-local NV12 conversion. The FFmpeg D3D context lock protects all
// immediate-context work from the decoder thread. WGL objects stay on the
// rendering thread. No decoder texture is registered directly with OpenGL.
#include <libavutil/hwcontext_d3d11va.h>
#include <d3dcompiler.h>
#include <GL/gl.h>

typedef HANDLE (WINAPI *OpenDX)(void*);
typedef BOOL (WINAPI *CloseDX)(HANDLE);
typedef HANDLE (WINAPI *RegisterDX)(HANDLE,void*,GLuint,GLenum,GLenum);
typedef BOOL (WINAPI *UnregisterDX)(HANDLE,HANDLE);
typedef BOOL (WINAPI *LockDX)(HANDLE,GLint,HANDLE*);
typedef void (APIENTRY *GfCopyImage)(GLuint,GLenum,GLint,GLint,GLint,GLint,
    GLuint,GLenum,GLint,GLint,GLint,GLint,GLsizei,GLsizei,GLsizei);
typedef struct {
    HGLRC gl;
    GLuint texture;
    HANDLE device, object;
    CloseDX close;
    UnregisterDX unregister;
    LockDX lock,unlock;
    GfCopyImage copy;
    ID3D11Device* owner;
    ID3D11Texture2D *nv12,*rgba;
    ID3D11ShaderResourceView *planes[2];
    ID3D11UnorderedAccessView *views[1];
    ID3D11ComputeShader *shader;
    int w,h;
} Bridge;

#define RELEASE(x) do {if(x)IUnknown_Release((IUnknown*)(x));}while(0)
void gf_bridge_free(Bridge* b) {
    if(!b)return;
    if(b->object)b->unregister(b->device,b->object);
    if(b->texture && b->gl==wglGetCurrentContext())glDeleteTextures(1,&b->texture);
    if(b->device)b->close(b->device);
    RELEASE(b->shader);
    RELEASE(b->planes[0]); RELEASE(b->planes[1]); RELEASE(b->views[0]);
    RELEASE(b->rgba); RELEASE(b->nv12);
    av_free(b);
}

// swscale x86 limited range fixed point rounding.
static const char shader_src[]=
"Texture2D<float> Y:register(t0); Texture2D<float2> UV:register(t1);"
"RWTexture2D<float4> image:register(u0);"
"float4 pixel(uint2 p){"
" int y=(int(round(Y[p]*255))-16)*9539>>13;"
" int2 c=int2(round(UV[p/2]*255))-128;"
" int3 rgb=y+int3((c.y*RV)>>13, ((c.x*GU)>>13)+((c.y*GV)>>13), (c.x*BU)>>13);"
" return float4(clamp(rgb,0,255)/255.0,1);}"
"[numthreads(16,16,1)] void main(uint3 id:SV_DispatchThreadID){"
" uint w,h;image.GetDimensions(w,h);uint2 p=id.xy;"
" if(p.x<w&&p.y<h)image[p]=pixel(p);"
"}";

static PROC extension(const char* name){
    PROC p=wglGetProcAddress(name);
    return ((uintptr_t)p<=3 || (intptr_t)p==-1)?NULL:p;
}
#define TRY(call) do{if(FAILED(call))goto fail;}while(0)
Bridge* gf_bridge_new(const AVFrame* f,int matrix){
    int w,h;
    if(gf_surface_info(f,&w,&h)<0 || w<32 || h<18 || !wglGetCurrentContext())return NULL;
    Bridge* b=av_mallocz(sizeof(*b));
    if(!b)return NULL;
    b->gl=wglGetCurrentContext(); b->w=w; b->h=h;
    AVHWFramesContext* frames=(void*)f->hw_frames_ctx->data;
    AVD3D11VADeviceContext* hw=frames->device_ctx->hwctx;
    ID3D11Device* d=b->owner=hw->device;
    OpenDX open=(OpenDX)extension("wglDXOpenDeviceNV");
    RegisterDX reg=(RegisterDX)extension("wglDXRegisterObjectNV");
    b->close=(CloseDX)extension("wglDXCloseDeviceNV");
    b->unregister=(UnregisterDX)extension("wglDXUnregisterObjectNV");
    b->lock=(LockDX)extension("wglDXLockObjectsNV");
    b->unlock=(LockDX)extension("wglDXUnlockObjectsNV");
    b->copy=(GfCopyImage)extension("glCopyImageSubData");
    if(!open||!reg||!b->close||!b->unregister||!b->lock||!b->unlock||!b->copy)goto fail;
    b->device=open(d);
    if(!b->device)goto fail;
    D3D11_TEXTURE2D_DESC desc={.Width=w,.Height=h,.ArraySize=1,.MipLevels=1,
        .Format=DXGI_FORMAT_NV12,.SampleDesc={1,0},.BindFlags=D3D11_BIND_SHADER_RESOURCE};
    TRY(ID3D11Device_CreateTexture2D(d,&desc,NULL,&b->nv12));
    for(int k=0;k<2;k++){
        D3D11_SHADER_RESOURCE_VIEW_DESC plane={.Format=k?DXGI_FORMAT_R8G8_UNORM:DXGI_FORMAT_R8_UNORM,
            .ViewDimension=D3D11_SRV_DIMENSION_TEXTURE2D,.Texture2D={0,1}};
        TRY(ID3D11Device_CreateShaderResourceView(d,(ID3D11Resource*)b->nv12,&plane,&b->planes[k]));
    }
    desc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.BindFlags=D3D11_BIND_UNORDERED_ACCESS|D3D11_BIND_SHADER_RESOURCE|D3D11_BIND_RENDER_TARGET;
    TRY(ID3D11Device_CreateTexture2D(d,&desc,NULL,&b->rgba));
    TRY(ID3D11Device_CreateUnorderedAccessView(d,(ID3D11Resource*)b->rgba,NULL,&b->views[0]));
    const int* table=sws_getCoefficients(matrix);
    char coeff[4][16];
    for(int i=0;i<4;i++)snprintf(coeff[i],sizeof(coeff[i]),"(%d)",(i>=2?-1:1)*((table[i]+4)/8));
    D3D_SHADER_MACRO macros[]={{"RV",coeff[0]},{"BU",coeff[1]},{"GU",coeff[2]},{"GV",coeff[3]},{NULL,NULL}};
    ID3DBlob *code=NULL,*err=NULL;
    HRESULT result=D3DCompile(shader_src,sizeof(shader_src)-1,NULL,macros,NULL,"main","cs_5_0",0,0,&code,&err);
    RELEASE(err);
    if(FAILED(result))goto fail;
    result=ID3D11Device_CreateComputeShader(d,ID3D10Blob_GetBufferPointer(code),ID3D10Blob_GetBufferSize(code),NULL,&b->shader);
    RELEASE(code);
    if(FAILED(result))goto fail;
    glGenTextures(1,&b->texture);
    if(!b->texture)goto fail;
    b->object=reg(b->device,b->rgba,b->texture,GL_TEXTURE_2D,0);
    if(!b->object)goto fail;
    return b;
fail:
    gf_bridge_free(b);
    return NULL;
}
int gf_gpu_matrix(Native* n,AVFrame* f){
    int w,h;
    if(gf_surface_info(f,&w,&h)<0 || (w%32) || h<18 || w<32 ||
       (f->flags&AV_FRAME_FLAG_INTERLACED))return -1;
    PixelInfo p=gf_native_pixels(n,f);
    if(p.frame_matrix||p.stream_matrix||p.premul)return -1;
    enum AVColorRange range=f->color_range;
    if(range==AVCOL_RANGE_UNSPECIFIED)range=n->stream->codecpar->color_range;
    if(range==AVCOL_RANGE_JPEG)return -1;
    enum AVColorSpace matrix=f->colorspace;
    if(matrix==AVCOL_SPC_UNSPECIFIED)matrix=n->stream->codecpar->color_space;
    return coefficients(matrix);
}
int gf_bridge_upload(Bridge* b,const AVFrame* f,GLuint dest){
    if(!b||b->gl!=wglGetCurrentContext()||!dest||b->w!=f->width||b->h!=f->height)return -1;
    AVHWFramesContext* frames=(void*)f->hw_frames_ctx->data;
    AVD3D11VADeviceContext* hw=frames->device_ctx->hwctx;
    if(hw->device!=b->owner)return -1;
    ID3D11DeviceContext* ctx=hw->device_context;
    hw->lock(hw->lock_ctx);
    D3D11_BOX box={0,0,0,b->w,b->h,1};
    ID3D11DeviceContext_CopySubresourceRegion(ctx,(ID3D11Resource*)b->nv12,0,0,0,0,
        (ID3D11Resource*)f->data[0],(UINT)(intptr_t)f->data[1],&box);
    ID3D11DeviceContext_CSSetShader(ctx,b->shader,NULL,0);
    ID3D11DeviceContext_CSSetShaderResources(ctx,0,2,b->planes);
    ID3D11DeviceContext_CSSetUnorderedAccessViews(ctx,0,1,b->views,NULL);
    ID3D11DeviceContext_Dispatch(ctx,(b->w+15)/16,(b->h+15)/16,1);
    ID3D11ShaderResourceView* empty[2]={0};
    ID3D11UnorderedAccessView* none[2]={0};
    ID3D11DeviceContext_CSSetShaderResources(ctx,0,2,empty);
    ID3D11DeviceContext_CSSetUnorderedAccessViews(ctx,0,1,none,NULL);
    ID3D11DeviceContext_CSSetShader(ctx,NULL,NULL,0);
    hw->unlock(hw->lock_ctx);
    if(!b->lock(b->device,1,&b->object))return -2;
    b->copy(b->texture,GL_TEXTURE_2D,0,0,0,0,dest,GL_TEXTURE_2D,0,0,0,0,b->w,b->h,1);
    if(!b->unlock(b->device,1,&b->object))return -3;
    return glGetError()==GL_NO_ERROR?0:-4;
}
#undef RELEASE
#undef TRY
