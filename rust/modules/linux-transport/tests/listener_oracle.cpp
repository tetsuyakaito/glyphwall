// SPDX-License-Identifier: GPL-3.0-or-later
#include "control/socket.cpp"
extern "C" void listener_mock(int,int);
extern "C" void listener_report(void);
extern "C" void listener_replace(void);
int main(int argc,char** argv){
    int mode=std::stoi(argv[1]);
    if(mode>=0)listener_mock(mode,std::stoi(argv[2]));
    std::string result="ok";
    try {
        gf::Socket listener;
        if(mode==20) listener_replace();
        if((mode>=10 && mode<=15)||mode==18) {
            result="empty-or-rejected";
            listener.acceptOne([&](gf::Client peer,gf::Options options){
                result=options.command;
                peer->reply({{"ack",true}});
            });
        }
    } catch(const std::exception& e){result="ERR:"+std::string(e.what());}
    std::cout<<result<<std::flush;
    if(mode>=0)listener_report();
    std::cout<<"\n";
}
