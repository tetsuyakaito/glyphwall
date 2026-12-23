// Test-only side-data fixtures; the product's transformation and alpha code is spliced in verbatim.
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstring>
#include <iostream>
#include <iterator>
#include <fstream>
#include <vector>
#include <stdexcept>
#include <memory>
struct Frame { int w=0,h=0; double sar=1.; std::vector<uint8_t> rgba; };
struct Side { int size; const uint8_t* data; };
struct AVFrame { const Side* data; int alpha_mode; };
struct AVCodecParameters { const Side* coded_side_data; int nb_coded_side_data; };
constexpr int AV_FRAME_DATA_DISPLAYMATRIX=0, AV_PKT_DATA_DISPLAYMATRIX=0, AVALPHA_MODE_PREMULTIPLIED=1;
const Side* av_frame_get_side_data(const AVFrame* f,int) { return f->data; }
const Side* av_packet_side_data_get(const Side* s,int n,int) { return n?s:nullptr; }
