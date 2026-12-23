// SPDX-License-Identifier: GPL-3.0-or-later
#include <iostream>
#include <stdexcept>
#include <string>
using DWORD=unsigned long;
using HANDLE=int;
constexpr DWORD ERROR_IO_PENDING=997, ERROR_PIPE_CONNECTED=535;
constexpr DWORD WAIT_OBJECT_0=0, INFINITE=0xffffffffUL;
constexpr int FALSE=0, TRUE=1;
struct OVERLAPPED { HANDLE hEvent; };
struct Event { HANDLE get() const { return 7; } };
Event event() { return {}; }
struct Stop { HANDLE get() const { return 3; } } stop;
DWORD last_error, signaled;
bool finish_ok;
std::string trace;
DWORD GetLastError() { return last_error; }
bool ConnectNamedPipe(HANDLE, OVERLAPPED*) { trace+='S'; return last_error==0; }
DWORD WaitForMultipleObjects(DWORD n, HANDLE* values, int all, DWORD ms) {
    if (n!=2 || values[0]!=stop.get() || values[1]!=event().get() || all || ms!=INFINITE)
        throw std::runtime_error("changed stop/ready wait wiring");
    trace+='W'; return signaled;
}
void CancelIoEx(HANDLE, OVERLAPPED*) { trace+='C'; }
bool GetOverlappedResult(HANDLE, OVERLAPPED*, DWORD*, int blocking) {
    trace+=blocking?'D':'F'; return finish_ok;
}
#include "listener_connect.inc"
int main() {
    while(std::cin>>last_error>>signaled>>finish_ok) {
        trace.clear();
        std::cout<<connect(11)<<" "<<trace<<"\n";
    }
}
