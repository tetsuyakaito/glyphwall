struct Stream {
    struct Impl {
        std::mutex mutex;
        std::deque<Sample> queue;
        std::condition_variable changed;
        double target=0.;
    } impl, *p=&impl;
    Picture at(double);
};
