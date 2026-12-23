// SPDX-License-Identifier: GPL-3.0-or-later
#include <QCoreApplication>
#include <QObject>
#include <QTemporaryDir>
#include <QUrl>

#include <string>

class Library final : public QObject {
    Q_OBJECT
public:
    QString chosenFolder;
    QString openedSelection;
    int chosenCount = 0;
    int opens = 0;
    mutable int countQueries = 0;

    QString folder() const { return chosenFolder; }
    int count() const { ++countQueries; return chosenCount; }
    void openFolder(QUrl url, QString selected) {
        chosenFolder = url.toLocalFile();
        openedSelection = selected;
        ++opens;
    }
    void remember(const QString& folder, const QString& selected) {
        emit folderSelection(folder, selected);
    }

signals:
    void folderSelection(const QString& folder, const QString& selected);
};

class Controller final : public QObject {
    Q_OBJECT
public:
    void receive(const QString& folder, const QString& selected) {
        emit statusReceived(folder, selected);
    }

signals:
    void statusReceived(QString directory, QString selected);
};

namespace gf {
std::string playlistInTestSpace;
std::string xdgPath(bool forPlaylist) {
    if (!forPlaylist) qFatal("wrong path request");
    return playlistInTestSpace;
}
std::string utf8(const std::string& path) { return path; }
}

// Exact pinned or transformed FolderState.cpp, minus the three includes
// above whose production peers may touch IPC or the user's configuration.
#include "implementation.inc"

static void need(bool condition, const char* text) {
    if (!condition) qFatal("%s", text);
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    QTemporaryDir temp;
    need(temp.isValid(), "temporary directory");
    QDir root(temp.path());
    need(root.mkdir("recent") && root.mkdir("playing") && root.mkdir("saved"), "test directories");
    const auto recent = root.filePath("recent");
    const auto playing = root.filePath("playing");
    const auto saved = root.filePath("saved");
    const auto history = root.filePath("config/picker.json");
    const auto playlist = root.filePath("config/playlist.json");
    gf::playlistInTestSpace = playlist.toStdString();
    need(FolderState{saved, "saved"}.save(playlist), "write isolated saved playlist");

    {
        Library lib;
        Controller picker;
        FolderState::attach(lib, picker, false);
        lib.remember(recent, "remembered");
        need(FolderState::load(history).selected == "remembered", "persist even when restore disabled");
        picker.receive(playing, "now");
        need(lib.opens == 0 && lib.countQueries == 0, "disabled restore left signals disconnected");
    }
    {
        Library lib;
        Controller picker;
        FolderState::attach(lib, picker, true);
        need(lib.opens == 0, "no restore before status");
        picker.receive(playing, "now");
        need(lib.opens == 1 && lib.chosenFolder == recent && lib.openedSelection == "remembered",
             "restore recent ahead of live or saved");
        lib.chosenFolder.clear(); // If the callback were still connected, it could restore again.
        picker.receive(playing, "again");
        need(lib.opens == 1, "restore is single-shot");
    }
    {
        Library lib;
        Controller picker;
        FolderState::attach(lib, picker, true);
        lib.chosenFolder = saved;
        picker.receive(playing, "now");
        need(lib.opens == 0 && lib.chosenFolder == saved && lib.countQueries == 0,
             "pending user folder wins without querying count");
        lib.chosenFolder.clear();
        picker.receive(playing, "again");
        need(lib.opens == 0, "one suppressed callback also consumes the single shot");
    }
    {
        Library lib;
        lib.chosenCount = 1; // User picked a candidate, without an active folder.
        Controller picker;
        FolderState::attach(lib, picker, true);
        picker.receive(playing, "now");
        need(lib.opens == 0 && lib.countQueries == 1, "pending user candidate wins");
    }
    {
        Library lib;
        Controller picker;
        FolderState::attach(lib, picker, true);
        const QString special = QString(1, QChar(ushort(0xd800))) + QChar(ushort(0));
        picker.receive(recent, special);
        need(lib.opens == 1 && lib.chosenFolder == recent && lib.openedSelection == special,
             "same-directory live override retains the original UTF-16 code units");
    }
    {
        need(QFile::remove(history), "clear only temp history to exercise playlist fallback");
        Library lib;
        Controller picker;
        FolderState::attach(lib, picker, true);
        picker.receive({}, {});
        need(lib.opens == 1 && lib.chosenFolder == saved && lib.openedSelection == "saved",
             "saved playlist fallback does not need live folder");
    }
    qInfo("PASS: six offline Qt status/selection signal scenarios.");
}

#include "qt-attach.moc"
