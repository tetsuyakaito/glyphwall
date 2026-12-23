// Fake codec supplies decoded timing records only; pacing bodies come from the pinned git object.
#include <algorithm>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <deque>
#include <cstring>
#include <iomanip>
#include <iostream>
#include <limits>
#include <memory>
#include <mutex>
#include <condition_variable>
#include <stdexcept>
#include <string>
#include <vector>
constexpr double epsilon=1e-8;
constexpr double forever=std::numeric_limits<double>::infinity();
constexpr int64_t AV_NOPTS_VALUE=std::numeric_limits<int64_t>::min();
constexpr int AVSEEK_FLAG_BACKWARD=1;
struct AvFrame { int id=0; int64_t duration=0, best_effort_timestamp=AV_NOPTS_VALUE; bool data[1]={false}; };
struct AvStream { int64_t duration=0,start_time=AV_NOPTS_VALUE;int index=0; };
struct Frame { int id; double pts,duration; std::vector<uint8_t> rgba; };
using Picture=std::shared_ptr<Frame>;
struct Sample { Picture picture; double begin=0,end=0; };
void av_frame_unref(AvFrame* p) { *p={}; }
void av_frame_move_ref(AvFrame* p,AvFrame* n) { *p=*n;*n={}; }
void avcodec_flush_buffers(int) {}
void check(int result,const char* msg) { if(result<0)throw std::runtime_error(msg); }
struct Source {
    std::vector<AvFrame> input;
    size_t cursor=0;
    AvFrame store{}, future{}, *frame=&store,*pending=&future;
    AvStream config{}, *stream=&config;
    int format=0,codec=0; bool draining=false;
    double tick=0,base=0,pts=0,next=0,rate=0;
    int64_t origin=AV_NOPTS_VALUE,lastSeek=AV_NOPTS_VALUE;
    bool still=false;
    int conversions=0,seeks=0,reads=0;
    Source(double t,int64_t dur,int64_t start,double fps,std::vector<AvFrame> data)
        : input(std::move(data)),tick(t),rate(fps) {
        stream->duration=dur;stream->start_time=start;
        if(!readFrame(frame))throw std::runtime_error("empty");
        origin=frame->best_effort_timestamp;
        lookAhead();
        still=!pending->data[0];
        if(still){rate=0;next=forever;}
    }
    bool readFrame(AvFrame* dst) {
        ++reads;
        if(cursor==input.size())return false;
        *dst=input[cursor++];return true;
    }
    int av_seek_frame(int,int,int64_t at,int flag){
        assert(flag==AVSEEK_FLAG_BACKWARD);
        ++seeks;lastSeek=at;cursor=0;return 0;
    }
    Picture pixels() { ++conversions;return std::make_shared<Frame>(Frame{frame->id,pts,still?0:next-pts,{}}); }
