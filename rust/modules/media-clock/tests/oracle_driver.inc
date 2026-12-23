uint64_t bits(double x){uint64_t b;std::memcpy(&b,&x,sizeof b);return b;}
int main(){
    for(std::string mode;std::cin>>mode;){
        if(mode=="clock"){
            double tick,rate;int64_t duration,start;int n,q;
            std::cin>>tick>>duration>>start>>rate>>n>>q;
            std::vector<AvFrame> frames(n);
            for(int i=0;i<n;++i){
                frames[i].id=i;
                std::cin>>frames[i].best_effort_timestamp>>frames[i].duration;
                frames[i].data[0]=true;
            }
            Decoder dec(tick,duration,start,rate>0.?rate:30.,std::move(frames));
            auto& src=dec.p->source;
            Picture last;
            for(int i=0;i<q;++i){
                std::string t;std::cin>>t;
                try {
                    auto p=dec.at(std::stod(t));
                    std::cout<<p->id<<' '<<bits(p->pts)<<' '<<bits(p->duration)<<' '<<bits(src.rate)<<' '<<src.still<<' '<<(p==last)<<' '<<src.conversions<<' '<<src.seeks<<' '<<src.lastSeek<<' '<<src.reads<<'\n';
                    last=p;
                }catch(const std::invalid_argument&){std::cout<<"invalid\n";}
            }
        }else{
            Stream stream;
            int n,ops;std::cin>>stream.p->target>>n>>ops;
            for(int i=0;i<n;++i){
                int id;double begin,end;std::cin>>id>>begin>>end;
                stream.p->queue.push_back({std::make_shared<Frame>(Frame{id,0,0,{}}),begin,end});
            }
            for(int i=0;i<ops;++i){
                std::string t;std::cin>>t;
                auto p=stream.at(std::stod(t));
                std::cout<<(p?p->id:-1)<<' '<<bits(stream.p->target)<<' '<<stream.p->queue.size()<<' ';
                if(!stream.p->queue.empty()){
                    auto& queue=stream.p->queue;
                    double time;
                    /* NEXT_TIME */
                    std::cout<<bits(time);
                }else std::cout<<'0';
                std::cout<<'\n';
            }
        }
    }
}
