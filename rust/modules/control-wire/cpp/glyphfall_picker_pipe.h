// SPDX-License-Identifier: GPL-3.0-or-later
#ifndef GLYPHFALL_PICKER_PIPE_H_INCLUDED
#define GLYPHFALL_PICKER_PIPE_H_INCLUDED
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct GlyphfallPipeBytes {
    const unsigned char *ptr;
    size_t len;
} GlyphfallPipeBytes;
enum {
    GLYPHFALL_PIPE_JSON = 0, GLYPHFALL_PIPE_SYSTEM = 1, GLYPHFALL_PIPE_MESSAGE = 2,
    GLYPHFALL_PIPE_OK = 0, GLYPHFALL_PIPE_BAD_ARGS = 1, GLYPHFALL_PIPE_PANIC = 2,
};
// Finish synchronously in this thread. Borrowed bytes are valid only during
// callback. Must not throw/unwind through this ABI.
typedef void (*GlyphfallPipeReceive)(void *, uint32_t, uint32_t, GlyphfallPipeBytes);
int32_t glyphfall_picker_windows_request(size_t argc, const GlyphfallPipeBytes *argv,
                                        uint32_t timeout_ms, void *ctx, GlyphfallPipeReceive receive);
#ifdef __cplusplus
}
#endif
#endif
