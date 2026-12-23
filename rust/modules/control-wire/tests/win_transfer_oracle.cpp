// SPDX-License-Identifier: GPL-3.0-or-later
#include <chrono>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>
using J=nlohmann::json;
using Clock=std::chrono::steady_clock;
using DWORD=unsigned long;
using HANDLE=int;
using BOOL=int;
constexpr DWORD ERROR_IO_PENDING=997, ERROR_TIMEOUT=1460, ERROR_MORE_DATA=234;
constexpr int WAIT_OBJECT_0=0, TRUE=1, FALSE=0;
struct OVERLAPPED { HANDLE hEvent; };
struct Event { HANDLE get() { return 7; } };
Event event() { return {}; }
DWORD remaining(Clock::time_point) { return 13; }
DWORD code=0;
DWORD GetLastError() { return code; }
struct Err { const char* action; DWORD code; };
[[noreturn]] void fail(const char* action, DWORD status=GetLastError()) { throw Err{action,status}; }
J row, trace;
BOOL step(const char* which,DWORD* n) {
    const bool ok=row[which][0];
    if(ok) *n=row[which][1]; else code=row[which][1];
    return ok;
}
BOOL ReadFile(HANDLE,char*,DWORD,DWORD* n,OVERLAPPED*) { trace.push_back("read");return step("begin",n); }
BOOL WriteFile(HANDLE,char*,DWORD,DWORD* n,OVERLAPPED*) { trace.push_back("write");return step("begin",n); }
DWORD WaitForSingleObject(HANDLE,DWORD) { trace.push_back("wait");return row["wait"]==true?0:258; }
void CancelIoEx(HANDLE,OVERLAPPED*) { trace.push_back("cancel"); }
BOOL GetOverlappedResult(HANDLE,OVERLAPPED*,DWORD* n,BOOL block) {
    trace.push_back(block?"drain":"complete");return step("complete",n);
}
#include "transfer.inc"
int main() {
    std::string line;
    while(std::getline(std::cin,line)){
        row=J::parse(line); trace=J::array();code=0;
        char unused[]={0};
        J result;
        try { auto n=transfer(0,unused,row["len"],row["write"]==true,{});result={{"count",n}}; }
        catch(const Err& e){result={{"action",e.action},{"code",e.code}};}
        catch(const std::exception& e){result={{"action",e.what()},{"code",nullptr}};}
        result["trace"]=trace;
        std::cout<<result.dump()<<'\n';
    }
}
