int main(){
 Desktop d{std::make_unique<Desktop::Impl>()};stub.state=d.p.get();d.p->refresh();
 std::string line;Output out{"",{0,0},false};int delay=-1;
 while(std::getline(std::cin,line)){
  std::istringstream in(line);char op;in>>op;stub.after=false;stub.log.clear();
  switch(op){
   case 'n':{bool b;in>>std::boolalpha>>b;stub={};d.p=std::make_unique<Desktop::Impl>(b);
             stub.state=d.p.get();d.p->refresh();delay=-1;out={"",{0,0},false};break;}
   case 't':{int64_t ns;in>>ns;stub.t=Clock::time_point(std::chrono::nanoseconds(ns));break;}
   case 'b':in>>stub.bounds.left>>stub.bounds.top>>stub.bounds.right>>stub.bounds.bottom;break;
   case 'f':in>>stub.flags;break;
   case 'j':in>>std::boolalpha>>stub.vis;break;
   case 'r':d.p->refresh();break;
   case 'a':d.begin("");break;
   case 'y':d.retry();break;
   case 'h':d.hide();break;
   case 'p':d.present("");break;
   case 'o':out=d.outputs().front();break;
   case 'd':{int timeoutMs;in>>timeoutMs;
    struct P{Clock::time_point checkAt;};P state{d.p->checkAt};const P* p=&state;int* delay_out=&delay;
