    *delay_out=delay;
    break;}
   case 'u':{Target f;in>>f.size.w>>f.size.h;d.submit(f);break;}
   case 'i':d.p->procedure(30,WM_DISPLAYCHANGE,0,0);break;
   case 'l':d.p->procedure(30,d.p->taskbarCreated,0,0);break;
   case 'e':d.p->procedure(d.p->window,WM_PAINT,0,0);break;
   case 'k':d.p->procedure(d.p->window,WM_DESTROY,0,0);break;
   case 'z':{unsigned w,h;in>>w>>h;d.p->procedure(d.p->window,WM_SIZE,0,intptr_t((h<<16)|w));break;}
  }
  const std::vector<std::string> messages={"","Primary monitor unavailable. Retry when connected.",
    "Cannot attach the OpenGL surface behind desktop icons. Retry when Explorer is ready.",
    "Desktop size changed. Retrying.","Desktop presentation failed. Retry to recreate the surface.",
    "The desktop changed before presentation. Retrying.","Desktop stacking order changed. Retrying."};
  int err=std::find(messages.begin(),messages.end(),d.hostError())-messages.begin();
  bool vis=d.visible();
  std::cout<<d.generation()<<' '<<d.p->checkAt.time_since_epoch().count()<<' '<<bool(d.p->window)<<' '<<vis<<' '<<err<<' '
   <<out.size.w<<' '<<out.size.h<<' '<<out.ready<<' '<<delay<<' '<<stub.log<<'\n';
 }
}
