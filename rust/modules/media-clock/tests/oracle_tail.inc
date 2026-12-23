};
struct Decoder {
    struct Impl {
        Source source;
        Sample current;
        Impl(double t,int64_t dur,int64_t start,double fps,std::vector<AvFrame> data) :
            source(t,dur,start,fps,std::move(data)),current(source.sample(0)) {}
    } impl, *p=&impl;
    Decoder(double t,int64_t dur,int64_t start,double fps,std::vector<AvFrame> data) :
        impl(t,dur,start,fps,std::move(data)) {}
    Picture at(double);
};
