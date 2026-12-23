template<class T> void wr(const T& v){std::cout.write(reinterpret_cast<const char*>(&v),sizeof v);}
int main(int argc,char** argv) {
    std::vector<uint8_t> raw;
    if (argc==2) { std::ifstream f(argv[1],std::ios::binary); raw.assign(std::istreambuf_iterator<char>(f),{}); }
    int w,h,alpha,fs,cs,source,n,d; std::array<int32_t,9> fm{},cm{};
    while(std::cin>>w>>h>>alpha>>fs>>cs>>source>>n>>d){
        for(auto* m:{&fm,&cm}) { for(int i:{0,1,3,4}) std::cin>>(*m)[i]; }
        auto out=std::make_shared<Frame>();out->w=w;out->h=h;out->sar=double(n)/d;
        for(int i=0;i<w*h;i++){
            if(source==1){
                auto it=raw.begin()+4*i;
                out->rgba.insert(out->rgba.end(),it,it+4);
            } else {
                // All possible (channel, alpha) pairs on the 256x256 fixture.
                out->rgba.push_back(i%256);
                out->rgba.push_back(255-i%256);
                out->rgba.push_back((i*47+11)%256);
                out->rgba.push_back((i/256)%256);
            }
        }
        Side f{fs,reinterpret_cast<const uint8_t*>(fm.data())},c{cs,reinterpret_cast<const uint8_t*>(cm.data())};
        AVFrame fr{fs<0?nullptr:&f,alpha}; AVCodecParameters cp{&c,cs<0?0:1};
        try { unpremultiply(out,&fr); orient(*out,&fr,&cp); }
        catch (const std::runtime_error& e) {std::cout.put(0);continue;}
        std::cout.put(1);wr(out->w);wr(out->h);wr(out->sar);
        std::cout.write(reinterpret_cast<const char*>(out->rgba.data()),out->rgba.size());
    }
}
