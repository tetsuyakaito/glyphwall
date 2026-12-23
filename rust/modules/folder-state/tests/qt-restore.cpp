// SPDX-License-Identifier: GPL-3.0-or-later
#include "FolderRestoreRust.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QTemporaryDir>

#include "original-history.inc"

static void need(bool condition, const char* text) {
    if (!condition)
        qFatal("%s", text);
}

static void writeFixture(const QString& fileName, const QByteArray& bytes) {
    QFile file(fileName);
    need(file.open(QIODevice::WriteOnly | QIODevice::Truncate), "open fixture");
    need(file.write(bytes) == bytes.size(), "write fixture");
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    QTemporaryDir workspace;
    need(workspace.isValid(), "temporary workspace");
    QDir dir(workspace.path());
    need(dir.mkdir("recent") && dir.mkdir("playing") && dir.mkdir("saved"), "make candidate dirs");
    FolderState recent{dir.filePath("recent"), "old"};
    FolderState playing{dir.filePath("playing"), "live"};
    FolderState saved{dir.filePath("saved"), "saved"};
    const QString historyPath = dir.filePath("state/picker.json");

    need(recent.save(historyPath), "original QSaveFile history write");
    auto result = gfChooseFolderRestore(FolderState::load(historyPath), playing, saved);
    need(result && result->directory == recent.directory && result->selected == recent.selected,
         "prioritize valid history");

    need(gf_folder_restore_can_start(1, 0, 0) == 1, "allow empty startup");
    need(gf_folder_restore_can_start(0, 0, 0) == 0, "respect disabled restore");
    need(gf_folder_restore_can_start(1, 1, 0) == 0, "respect folder selected while pending");
    need(gf_folder_restore_can_start(1, 0, 1) == 0, "respect candidate selected while pending");

    result = gfChooseFolderRestore(FolderState{"relative", "bad"}, playing, saved);
    need(result && result->directory == playing.directory && result->selected == playing.selected,
         "use playing after invalid history");
    result = gfChooseFolderRestore(FolderState{dir.filePath("gone"), "bad"}, {}, saved);
    need(result && result->directory == saved.directory && result->selected == saved.selected,
         "use saved after missing history and no live folder");
    need(!gfChooseFolderRestore({}, {}, {}), "no candidate when none is valid");

    const auto encodedDirectory = QJsonDocument(QJsonObject{{"directory", recent.directory}})
                                      .toJson(QJsonDocument::Compact);
    const auto jsonPrefix = encodedDirectory.left(encodedDirectory.size() - 1) + ",\"selected\":\"";
    for (const auto unit : {ushort(0xd800), ushort(0xdc00), ushort(0)}) {
        QByteArray literal;
        if (unit == 0)
            literal.append('\0'); // Qt accepts this raw NUL in a JSON string.
        else
            literal = unit == 0xd800 ? "\\ud800" : "\\udc00";
        writeFixture(historyPath, jsonPrefix + literal + "\"}");
        const auto loaded = FolderState::load(historyPath);
        const QString expected(1, QChar(unit));
        need(loaded.directory == recent.directory && loaded.selected == expected,
             "original parser retains original UTF-16 code units");
        result = gfChooseFolderRestore(loaded, playing, saved);
        need(result && result->selected == expected, "preserve unusual history exactly");
        result = gfChooseFolderRestore(recent, {recent.directory, loaded.selected}, saved);
        need(result && result->directory == recent.directory && result->selected == expected,
             "preserve unusual live selection while overriding same directory history");
    }
    qInfo("PASS: Qt folder restore priority, pending user selection, and exact history code units.");
}
