#pragma once
extern "C" {
#include <libswscale/swscale.h>
}
#if LIBSWSCALE_VERSION_MAJOR < 10
// FFmpeg 7 lacks the pointer-to-pointer deallocation entry point. This compile-time
// compatibility helper translates only ownership cleanup, not decoder behavior.
inline void sws_free_context(SwsContext** source){
    if(source){sws_freeContext(*source);*source=nullptr;}
}
#endif
