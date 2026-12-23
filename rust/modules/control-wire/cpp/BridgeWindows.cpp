#include "Bridge.hpp"
#include "PickerPipeRust.hpp"
#include <QFutureWatcher>
#include <QtConcurrentRun>
#include <windows.h>

void Bridge::finish(Reply response) {
    auto done = std::move(callback);
    deleteLater();
    done(std::move(response));
}

void Bridge::send(gf::Args args, std::function<void(Reply)> then) {
    callback = std::move(then);
    auto* watcher = new QFutureWatcher<Reply>(this);
    connect(watcher, &QFutureWatcher<Reply>::finished, this, [this, watcher] {
        finish(watcher->result());
    });
    // The worker never captures the picker, so destroying a picker safely drops its reply.
    watcher->setFuture(QtConcurrent::run([args = std::move(args)] {
        Reply response;
        try {
            if (args.empty())
                throw std::invalid_argument("Missing command");
            response.data = gf::pickerRequest(args, args.front() == "status" ? 1500 : 8000);
            response.error = QString::fromStdString(response.data.value("error", std::string{}));
        } catch (const std::system_error& e) {
            response.error = QString::fromUtf8(e.what());
            response.absent = e.code().value() == ERROR_FILE_NOT_FOUND;
            response.timeout = e.code().value() == ERROR_TIMEOUT;
        } catch (const std::exception& e) {
            response.error = QString::fromUtf8(e.what());
        }
        return response;
    }));
}
