// SPDX-License-Identifier: GPL-3.0-or-later
#include "glyphfall_picker_pipe.h"
#include <stdio.h>
#include <string.h>
static void received(void *ctx, uint32_t kind, uint32_t code, GlyphfallPipeBytes payload) {
    int *result = (int *)ctx;
    *result = (int)kind;
    printf("response-kind=%u code=%u length=%zu\n", (unsigned)kind, (unsigned)code, payload.len);
}
int main(int argc, char **argv) {
    // The linked smoke probe remains inert unless a future Windows operator
    // explicitly requests a status-only exchange with the production daemon.
    if (argc != 2 || strcmp(argv[1],"--status-explicitly") != 0) return 0;
    int result=-1;
    const GlyphfallPipeBytes command = {(const unsigned char *)"status",6};
    int32_t rc=glyphfall_picker_windows_request(1,&command,1500,&result,received);
    return rc==GLYPHFALL_PIPE_OK && result>=0 ? 0 : 1;
}
