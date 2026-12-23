/* Confirms the Windows x64 header ABI mirrored by Rust in src/gl/wgl.rs. */
#include <stddef.h>
#include <windows.h>
_Static_assert(sizeof(WNDCLASSW)==72, "WNDCLASSW x64 size");
_Static_assert(offsetof(WNDCLASSW,lpfnWndProc)==8, "WNDPROC offset");
_Static_assert(offsetof(WNDCLASSW,hInstance)==24, "HINSTANCE offset");
_Static_assert(offsetof(WNDCLASSW,lpszClassName)==64, "wide class name offset");
_Static_assert(sizeof(PIXELFORMATDESCRIPTOR)==40, "PFD size");
_Static_assert(offsetof(PIXELFORMATDESCRIPTOR,dwFlags)==4, "PFD flags offset");
_Static_assert(offsetof(PIXELFORMATDESCRIPTOR,iPixelType)==8, "PFD pixel type offset");
_Static_assert(offsetof(PIXELFORMATDESCRIPTOR,cColorBits)==9, "PFD color offset");
_Static_assert(offsetof(PIXELFORMATDESCRIPTOR,cAlphaBits)==16, "PFD alpha offset");
_Static_assert(offsetof(PIXELFORMATDESCRIPTOR,dwLayerMask)==28, "PFD layer offset");
_Static_assert(CS_OWNDC==0x20 && PFD_DOUBLEBUFFER==1 && PFD_DRAW_TO_WINDOW==4, "WGL flags");
_Static_assert(PFD_SUPPORT_OPENGL==0x20 && PFD_TYPE_RGBA==0, "WGL pixel flags");
_Static_assert(WS_EX_TOOLWINDOW==0x80 && WS_EX_NOACTIVATE==0x08000000 && WS_POPUP==0x80000000, "window styles");
_Static_assert(ERROR_CLASS_ALREADY_EXISTS==1410, "window class duplicate code");
