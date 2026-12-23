// SPDX-License-Identifier: GPL-3.0-or-later
#include "Library.hpp"
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QImage>
#include <QTemporaryDir>
#include <QThread>
#include <algorithm>
#include <functional>
#include <iostream>
#include <stdexcept>
void check(bool yes,const char* where) { if (!yes) throw std::runtime_error(where); }
void wait(std::function<bool()> f,const char* where) {
    QElapsedTimer t;t.start();
    while(t.elapsed()<6000) {
        QCoreApplication::processEvents();
        if(f()) return;
        QThread::msleep(3);
    }
    throw std::runtime_error(where);
}
int main(int n,char** args) {
    QCoreApplication app(n,args);
    try {
        QTemporaryDir dir;
        check(dir.isValid(),"temp folder");
        QTemporaryDir empty;
        const auto nested=dir.filePath("Summer # 夏");
        check(QDir().mkdir(nested),"Summer folder");
        QImage photo(31,19,QImage::Format_RGB32);
        photo.fill(Qt::blue);
        const auto first=dir.filePath("Ocean.PNG");
        const auto second=dir.filePath("z-Motion.Mp4");
        const auto selected=nested+"/Sunrise.png";
        check(photo.save(first),"Ocean");
        check(QFile(second).open(QFile::WriteOnly),"Motion");
        check(photo.save(nested+"/Cloud.png"),"Cloud");
        check(photo.save(selected),"Sunrise");
        check(QFile(dir.filePath("ignore.txt")).open(QFile::WriteOnly),"ignore");
        Library source, browser(nullptr,Library::Mode::Browser);
        QString current;
        QObject::connect(&source,&Library::selected,[&](QString s){current=s;});
        QObject::connect(&browser,&Library::folderChosen,&source,&Library::openFolder);
        source.openFolder(QUrl::fromLocalFile(dir.path()));
        wait([&]{return !source.scanning()&&source.count()==2;},"source filter");
        check(current==first,"initial selection");
        const auto roles=source.roleNames();
        check(source.index(1).data(roles.key("video")).toBool(),"video role");
        source.viewport(1,1);
        wait([&]{return source.index(1).data(roles.key("unreadable")).toBool();},"unreadable role");
        check(source.index(0).data(roles.key("thumbnail")).toString().isEmpty(),"viewport skips first");
        source.viewport(0,0);
        wait([&]{return !source.index(0).data(roles.key("thumbnail")).toString().isEmpty();},"still thumb");
        browser.browse(dir.path());
        wait([&]{return !browser.scanning()&&browser.count()==3;},"browser list");
        check(browser.directoryCount()==1,"folders first");
        browser.filter("OCeaN");
        check(browser.count()==1&&browser.directoryCount()==0,"case-insensitive filter");
        browser.viewport(0,0);
        wait([&]{return !browser.index(0).data(roles.key("thumbnail")).toString().isEmpty();},"filter thumbnail");
        const auto url=browser.index(0).data(roles.key("thumbnail")).toString();
        browser.filter("");
        check(browser.index(1).data(roles.key("thumbnail")).toString()==url,"stable thumb cache key");
        browser.filter("夏");
        check(browser.count()==1&&browser.directoryCount()==1,"Japanese folder");
        browser.select(0);
        wait([&]{return !browser.scanning()&&browser.count()==2;},"subfolder");
        browser.filter("sun");
        browser.select(0);
        check(current==first,"browsing does not select");
        browser.useFolder();
        wait([&]{return current==selected&&source.current()==1;},"confirmed preferred choice");
        for (int i=0;i<50;++i) source.openFolder(QUrl::fromLocalFile(dir.path()));
        source.openFolder(QUrl::fromLocalFile(empty.path()));
        wait([&]{return !source.scanning()&&source.count()==0;},"cancel obsolete scan");
        check(source.notice()=="No supported images or videos in this folder.","empty notice");
        std::cout<<"PASS: real Qt Library async list, filter, preferred row, cancel, viewport, thumbnail and cache.\n";
        return 0;
    } catch (const std::exception& e) {std::cerr<<e.what()<<'\n'; return 1;}
}
