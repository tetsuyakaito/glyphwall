#pragma once
#include <wayland-client.h>
#include <wayland-egl.h>
#include <epoxy/egl.h>
#include <epoxy/gl.h>
#include <memory>
#include <stdexcept>
#include <vector>
#include <string>
extern "C" void mock_fixture(int);
extern "C" void mock_phase(int);
namespace gf{
struct Size{int w=1920,h=1080;bool operator==(const Size&)const=default;};
struct Output{std::string name;Size size;bool ready;};
namespace native {
struct Backend{
    EGLDisplay egl=EGL_NO_DISPLAY;EGLConfig config=nullptr;EGLContext context=EGL_NO_CONTEXT;
    void initialize(EGLenum,void*);void bind(EGLSurface);void release(EGLSurface);void swap(EGLSurface);void terminate();
    virtual ~Backend()=default;
    virtual std::vector<Output> outputs()const=0;virtual void begin(const std::string&)=0;
    virtual void present(const std::string&)=0;virtual void dispatch(int,int)=0;
};
int waitFor(int,int,int,bool=false);
}
}
