// SPDX-License-Identifier: GPL-3.0-or-later
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>
_Static_assert(sizeof(struct stat)==144 && offsetof(struct stat,st_dev)==0 && offsetof(struct stat,st_ino)==8 &&
    offsetof(struct stat,st_mode)==24 && offsetof(struct stat,st_uid)==28, "Rust lstat ABI mismatch");
_Static_assert(sizeof(struct sockaddr_un)==110 && offsetof(struct sockaddr_un,sun_path)==2, "Rust address ABI mismatch");
_Static_assert(sizeof(struct pollfd)==8 && offsetof(struct pollfd, events)==4, "Rust poll ABI mismatch");
static int mode=-1, count, calls=0, lock_fd=-1, sock_fd=-1, peer_fd=-1, path_id=0, unlink_count=0, bad=0;
static uint64_t event_trace;
static const char packet[]="{\"version\":1,\"args\":[\"stop\"]}";
static char reply[160];
static size_t written;
int __real_open(const char *, int, ...);
int __real_flock(int,int);
int __real_socket(int,int,int);
int __real_lstat(const char *, struct stat *);
int __real_unlink(const char *);
int __real_bind(int,const struct sockaddr*,socklen_t);
int __real_chmod(const char *,mode_t);
int __real_listen(int,int);
int __real_accept4(int,struct sockaddr*,socklen_t*,int);
int __real_poll(struct pollfd*,nfds_t,int);
ssize_t __real_recv(int,void *,size_t,int);
ssize_t __real_send(int,const void *,size_t,int);
static void check(int ok) { if (!ok) bad++; }
static void event(unsigned code) { event_trace=(event_trace<<4)|code; }
static int err(int e) { errno=e;return -1; }
static int has_fd(int fd) { return fd>=0 && fcntl(fd,F_GETFD)!=-1; }
static void checkpath(const char *path,const char *relative) {
    size_t n=strlen(path), end=strlen(relative);
    check(n>=end && !strcmp(path+n-end,relative));
}
void listener_mock(int scenario,int bytes){
    mode=scenario;count=bytes;path_id=(mode==4?4:mode==5?5:mode==6?6:mode==17?7:0);
}
void listener_report(void){
    printf("|bad=%d|trace=%llx|lookup=%d|unlink=%d|lock=%d|socket=%d|peer=%d|sent=%zu|body=%s",
        bad,(unsigned long long)event_trace,calls,unlink_count,has_fd(lock_fd),has_fd(sock_fd),has_fd(peer_fd),written,reply);
    fflush(stdout);
}
void listener_replace(void) { path_id=7; }
int __wrap_open(const char *path,int flags,...){
    __builtin_va_list ap;__builtin_va_start(ap,flags);
    unsigned perm=(flags&O_CREAT)?__builtin_va_arg(ap,unsigned):0;
    __builtin_va_end(ap);
    if(mode<0)return __real_open(path,flags,perm);
    event(1);checkpath(path,"/glyphfall.sock.lock");
    check(flags==(O_CLOEXEC|O_CREAT|O_RDWR|O_NOFOLLOW) && perm==0600);
    if(mode==1)return err(ELOOP);
    return lock_fd=__real_open("/dev/null",O_RDONLY);
}
int __wrap_flock(int fd,int op){
    if(mode<0)return __real_flock(fd,op);
    event(2);check(fd==lock_fd && op==(LOCK_EX|LOCK_NB));
    return mode==2?err(EWOULDBLOCK):0;
}
int __wrap_socket(int domain,int type,int protocol){
    if(mode<0)return __real_socket(domain,type,protocol);
    event(3);check(domain==AF_UNIX && type==(SOCK_SEQPACKET|SOCK_NONBLOCK|SOCK_CLOEXEC) && protocol==0);
    return mode==3?err(EMFILE):(sock_fd=__real_open("/dev/null",O_RDONLY));
}
int __wrap_lstat(const char *path,struct stat *st){
    if(mode<0)return __real_lstat(path,st);
    calls++;checkpath(path,"/glyphfall.sock");
    if(!path_id)return err(ENOENT);
    memset(st,0,sizeof(*st));
    st->st_uid=getuid()+(path_id==6);
    st->st_mode=(path_id==4?S_IFREG:path_id==7?S_IFLNK:S_IFSOCK)|0600;
    st->st_dev=2;st->st_ino=path_id;
    return 0;
}
int __wrap_unlink(const char *path){
    if(mode<0)return __real_unlink(path);
    checkpath(path,"/glyphfall.sock");unlink_count++;
    path_id=0;
    return 0;
}
int __wrap_bind(int fd,const struct sockaddr* s,socklen_t len){
    if(mode<0)return __real_bind(fd,s,len);
    event(4);check(fd==sock_fd && len==sizeof(struct sockaddr_un) && s->sa_family==AF_UNIX);
    checkpath(((const struct sockaddr_un*)s)->sun_path,"/glyphfall.sock");
    if(mode==7)return err(EADDRINUSE);
    path_id=(mode==16?7:3);
    return 0;
}
int __wrap_chmod(const char *path,mode_t permissions){
    if (mode<0)return __real_chmod(path,permissions);
    event(5);checkpath(path,"/glyphfall.sock");check(permissions==0600);
    return mode==8?err(EPERM):0;
}
int __wrap_listen(int fd,int backlog){
    if(mode<0)return __real_listen(fd,backlog);
    event(6);check(fd==sock_fd && backlog==64);
    return mode==9?err(EINVAL):0;
}
int __wrap_accept4(int fd,struct sockaddr* address,socklen_t* len,int flags){
    if(mode<0)return __real_accept4(fd,address,len,flags);
    event(7);check(fd==sock_fd && !address && !len && flags==(SOCK_CLOEXEC|SOCK_NONBLOCK));
    if(mode==10)return err(EAGAIN);
    return peer_fd=__real_open("/dev/null",O_RDONLY);
}
int __wrap_poll(struct pollfd* fds,nfds_t n,int timeout){
    if(mode<0)return __real_poll(fds,n,timeout);
    event(8);check(n==1 && fds->fd==peer_fd && fds->events==POLLIN && timeout==100);
    return mode==11?0:mode==12?err(EINTR):1;
}
ssize_t __wrap_recv(int fd,void *buf,size_t size,int flags){
    if(mode<0)return __real_recv(fd,buf,size,flags);
    event(9);check(fd==peer_fd && size==65536 && flags==MSG_TRUNC);
    if(mode==13)return err(EAGAIN);
    if(mode==14)return 0;
    if(mode==15)return 65537;
    size_t k=count?(size_t)count:sizeof(packet)-1;
    check(k>=sizeof(packet)-1 && k<=size);
    if (k>size||k<sizeof(packet)-1)return err(EINVAL);
    memcpy(buf,packet,sizeof(packet)-1);memset((char*)buf+sizeof(packet)-1,' ',k-sizeof(packet)+1);
    return k;
}
ssize_t __wrap_send(int fd,const void *buf,size_t size,int flags){
    if(mode<0)return __real_send(fd,buf,size,flags);
    event(10);check(fd==peer_fd && flags==MSG_NOSIGNAL && size<sizeof(reply));
    written=size;if (size>=sizeof(reply))return err(EMSGSIZE);
    memcpy(reply,buf,size);reply[size]='\0';return size;
}
