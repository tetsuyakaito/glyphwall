int main(){int count;while(std::cin>>count){
 g={};int s,p,i,w,a,b;RECT bounds{};std::cin>>g.pid>>g.shell>>g.p>>g.top>>s>>p>>i>>w>>a>>b>>g.phase[0]>>g.phase[1]>>g.flip>>bounds.left>>bounds.top>>bounds.right>>bounds.bottom;
 g.n.resize(count+1);for(int j=1;j<=count;++j){auto& n=g.n[j];std::cin>>n.pid>>n.parent>>n.next>>n.cls>>n.layer>>n.vis>>n.known>>n.late>>n.r.left>>n.r.top>>n.r.right>>n.r.bottom;}
 Shell given{h(p),h(i),h(w)};auto before=locate(h(g.p),owner(h(g.shell)),bounds);auto d=dimensions(bounds);
 std::cout<<d.w<<' '<<d.h<<' '<<above(h(a),h(b))<<' '<<covers(h(a),bounds)<<' '<<given.raised()<<' '<<given.valid(h(s),bounds)<<' '<<before.valid(h(s),bounds)<<' '<<id(before.parent)<<' '<<id(before.icons)<<' '<<id(before.wallpaper)<<' ';
 auto after=discover(bounds);std::cout<<id(after.parent)<<' '<<id(after.icons)<<' '<<id(after.wallpaper)<<' '<<after.valid(h(s),bounds)<<' '<<g.calls<<'\n';
}}
