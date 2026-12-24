// SPDX-License-Identifier: GPL-3.0-or-later
#include <unistd.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <fcntl.h>
#include <errno.h>
#include <poll.h>
static int active=0,mode,n,fields[8]={0,0,0,-1,-1,0,0,0}; static char path[109];
void set_mock(int m,int count){active=1;mode=m;n=count;}
int get_mock(int key){return fields[key];}
const char* mock_path(void){return path;}
int __real_socket(int,int,int);int __real_connect(int,const struct sockaddr*,socklen_t);
ssize_t __real_recv(int,void*,size_t,int);ssize_t __real_send(int,const void*,size_t,int);int __real_poll(struct pollfd*,nfds_t,int);
int __wrap_socket(int a,int b,int c){if(!active)return __real_socket(a,b,c);fields[0]=a;fields[1]=b;if(mode==-3){errno=EMFILE;return -1;}return open("/dev/null",O_RDONLY);}
int __wrap_connect(int fd,const struct sockaddr* buf,socklen_t size){if(!active)return __real_connect(fd,buf,size);fields[2]=size;memcpy(path,((struct sockaddr_un*)buf)->sun_path,108);if(mode==-4){errno=ECONNREFUSED;return -1;}return 0;}
ssize_t __wrap_recv(int fd,void* dst,size_t size,int f){if(!active)return __real_recv(fd,dst,size,f);fields[7]=f;if(n==-1){errno=EAGAIN;return -1;}if(n>=2){memset(dst,' ',size<(size_t)n?size:(size_t)n);memcpy(dst,"{}",2);}return n;}
ssize_t __wrap_send(int fd,const void* buf,size_t size,int f){if(!active)return __real_send(fd,buf,size,f);fields[3]=size;fields[6]=f;return size;}
int __wrap_poll(struct pollfd* p,nfds_t n,int timeout){if(!active)return __real_poll(p,n,timeout);fields[4]=timeout;fields[5]=p->events;return mode;}
