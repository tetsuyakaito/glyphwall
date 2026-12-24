// SPDX-License-Identifier: GPL-3.0-or-later
#include "control/socket.cpp"
#include <fcntl.h>
#include <sstream>
static bool mock=false;
static int mode=1, expected=0, seenmask=0, sent=-1, polled=-1, flags=0, addrlen=0, recvflags=0, sendflags=0, argfamily=0;
static std::string addresspath;
extern "C" int __real_socket(int,int,int);
extern "C" int __real_connect(int,const sockaddr*,socklen_t);
extern "C" ssize_t __real_recv(int,void*,size_t,int);
extern "C" ssize_t __real_send(int,const void*,size_t,int);
extern "C" int __real_poll(pollfd*,nfds_t,int);
extern "C" int __wrap_socket(int a,int b,int c){
 if(!mock) return __real_socket(a,b,c);
 flags=b;argfamily=a; if(mode==-3) {errno=EMFILE;return -1;} return open("/dev/null",O_RDONLY);
}
extern "C" int __wrap_connect(int fd,const sockaddr* addr,socklen_t len){
 if(!mock) return __real_connect(fd,addr,len);addrlen=len;addresspath=((const sockaddr_un*)addr)->sun_path;
 if(mode==-4){errno=ECONNREFUSED;return -1;}return 0;
}
extern "C" ssize_t __wrap_recv(int fd,void* data,size_t size,int f){
 if(!mock) return __real_recv(fd,data,size,f);recvflags=f;
 if(expected==-1){errno=EAGAIN;return -1;}
 if(expected>=2){memset(data,' ',std::min<int>(size,expected));memcpy(data,"{}",2);}
 return expected;
}
extern "C" ssize_t __wrap_send(int fd,const void* data,size_t size,int f){
 if(!mock) return __real_send(fd,data,size,f);sent=size;sendflags=f;return size;
}
extern "C" int __wrap_poll(pollfd* p,nfds_t n,int timeout){
 if(!mock) return __real_poll(p,n,timeout);seenmask=p->events;polled=timeout;return mode;
}
int main(int argc,char** av){
 std::string k=av[1],result;
 try{
  if(k=="runtime")result=gf::runtime().string();
  else if(k=="xdg")result=gf::xdgPath(std::stoi(av[2])).string();
  else if(k=="address"){auto a=gf::address(av[2]);result=std::to_string(a.sun_family)+":"+std::string(a.sun_path);}
  else if(k=="open"){mock=std::stoi(av[2])!=0;mode=std::stoi(av[3]);auto p=gf::openControl(std::stoi(av[4]));result="ok";}
  else if(k=="client"){mock=true;mode=std::stoi(av[2]);expected=std::stoi(av[3]);gf::client(gf::Options({"stop"}));result="ok";}
  else if(k=="peer"){mock=true;gf::Peer p(-1);p.reply(std::string(std::stoi(av[2]),'a'));result="ok";}
 } catch(const std::exception& e){result="ERR:"+std::string(e.what());}
 std::cout<<result;
 if(k=="open" && mock)std::cout<<'|'<<argfamily<<','<<flags<<','<<addrlen<<','<<addresspath;
 if(k=="client")std::cout<<'|'<<sent<<','<<polled<<','<<seenmask<<','<<sendflags<<','<<recvflags;
 if(k=="peer")std::cout<<'|'<<sent<<','<<sendflags;
 std::cout<<"\n";
}
