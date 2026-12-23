// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include <glyphfall/control.hpp>
#include <QObject>
#include <functional>

struct Reply {
    gf::Json data;
    QString error;
    bool absent = false, timeout = false;
};
// One asynchronous v1 exchange; the fd and byte protocol are owned by Rust.
class Bridge final : public QObject {
    void* session = nullptr;
    std::function<void(Reply)> callback;
    void finish(Reply response);
    void deliver(int event);
  public:
    explicit Bridge(QObject* owner) : QObject(owner) {}
    ~Bridge() override;
    void send(gf::Args args, std::function<void(Reply)> then);
#ifdef GF_PICKER_TEST_MOCK
    // Test executables only: explicitly select a non-network peer for this send.
    void mockForTest(gf::Json config, int readyDelayMs) {
        mock = std::move(config);
        mockDelay = readyDelayMs;
    }
  private:
    gf::Json mock;
    int mockDelay = -1;
#endif
};
