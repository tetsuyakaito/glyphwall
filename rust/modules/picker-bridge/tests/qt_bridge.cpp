// SPDX-License-Identifier: GPL-3.0-or-later
#include "Bridge.hpp"
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QTimer>
#include <iostream>
#include <vector>
int main(int argc,char** argv) {
    QCoreApplication app(argc,argv);
    QObject group;
    QElapsedTimer clock;
    clock.start();
    bool armed=false;
    struct Case {gf::Args args; gf::Json setup; int delay; QString error; bool absent,timeout; int ms;};
    std::vector<Case> cases={
        {{"status","--json"},{{"data","{\"outputs\":[]}"}},0,"",false,false,0},
        {{"adjust","--fps","30"},{{"data","{\"ok\":true}"}},0,"",false,false,0},
        {{"status"},{{"data","[]"}},0,"Malformed daemon reply.",false,false,0},
        {{"status"},{{"data","{\"error\":42}"}},0,"[json.exception.type_error.302] type must be string, but is number",false,false,0},
        {{"status"},{{"data","{\"error\":\"not started\"}"}},0,"not started",false,false,0},
        {{"status"},{{"open_error","no endpoint"},{"absent",true}},0,"no endpoint",true,false,0},
        {{"status"},{{"open_error","permission denied"},{"absent",false}},0,"permission denied",false,false,0},
        {{"adjust"},{{"fail_send",true}},0,"Cannot send Glyphfall control packet.",false,false,0},
        {{"set",std::string(65'536,'x')},{{"data","{}"}},0,"Cannot send Glyphfall control packet.",false,false,0},
        {{"status"},{{"data","{}"},{"reported_size",65'537}},0,"Empty or oversized control packet",false,false,0},
        {{"status"},{{"fail_read","read error"}},0,"read error",false,false,0},
        {{"status"},{{"data","{}"}},1850,"Daemon timed out.",false,true,1500},
        {{"adjust"},{{"data","{}"}},-1,"Daemon timed out.",false,true,8000}
    };
    std::vector<int> counts(cases.size());
    bool ok=true;
    for(std::size_t i=0;i<cases.size();++i) {
        const auto& c=cases[i];
        auto b=new Bridge(&group);
        b->mockForTest(c.setup,c.delay);
        b->send(c.args,[&,i](Reply r){
            const auto& expected=cases[i];
            ++counts[i];
            const auto ms=clock.elapsed();
            const bool time=expected.ms==0 || (ms>=expected.ms-500 && ms<=expected.ms+1100);
            if (!armed || !time || counts[i]!=1 || r.error!=expected.error ||
                r.absent!=expected.absent || r.timeout!=expected.timeout ||
                (i==0 && r.data["outputs"]!=gf::Json::array()) || (i==1 && r.data["ok"]!=true)) {
                std::cerr << "case " << i << " failed, " << r.error.toStdString() << " at " << ms << " ms\n";
                ok=false;
            }
            if(expected.timeout) std::cout << cases[i].args[0] << " timeout callback at " << ms << " ms\n";
        });
    }
    auto cancelled=new Bridge(&group);
    cancelled->mockForTest({{"data","{}"}},0);
    cancelled->send({"status"},[&](Reply){ok=false;});
    delete cancelled; // deferred start cannot call into a destroyed Bridge
    armed=true;
    QTimer::singleShot(9250,&app,&QCoreApplication::quit);
    app.exec();
    for(auto n:counts) if(n!=1) ok=false;
    if(!ok) return 1;
    std::cout << "PASS: " << cases.size() << " Qt mock peer exchanges, deferred one-shot completion and destroyed bridge suppression.\n";
}
