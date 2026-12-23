// SPDX-License-Identifier: GPL-3.0-or-later
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QTemporaryDir>
#include <iostream>
struct FolderState {
    QString directory, selected;
    static FolderState load(const QString&);
    bool save(const QString&) const;
};
#include "original-history.inc"
static FolderState folder(QJsonValue v) {
    return {v["directory"].toString(), v["selected"].toString()};
}
static QJsonValue json(FolderState s) {
    return QJsonObject{{"directory", s.directory}, {"selected", s.selected}};
}
static QJsonValue run(QJsonObject q, QString temp) {
    const QString fileName = temp + "/picker.json";
    if (q["op"] == "load") {
        QFile file(fileName);
        if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
            throw std::runtime_error("Cannot create test fixture");
        file.write(q["bytes"].toString().toUtf8());
        file.close();
        return json(FolderState::load(fileName));
    }
    if (q["op"] == "save") {
        if (!folder(q["state"]).save(fileName)) throw std::runtime_error("Cannot save");
        QFile result(fileName);
        if (!result.open(QIODevice::ReadOnly)) throw std::runtime_error("Cannot read");
        return QString::fromUtf8(result.readAll());
    }
    // Restore-selection logic, with the GUI and QFileInfo calls replaced by
    // observations passed into this harness.
    if (!q["restore"].toBool() || !q["current"].toString().isEmpty() || q["count"].toInt())
        return QJsonValue::Null;
    const auto playing = folder(q["playing"]);
    auto recent = folder(q["recent"]);
    if (recent.directory == playing.directory && !playing.selected.isEmpty())
        recent.selected = playing.selected;
    for (const auto& state : {recent, playing, folder(q["saved"])}) {
        if (state.directory.isEmpty()) continue;
        if (q["available"].toArray().contains(state.directory)) return json(state);
    }
    return QJsonValue::Null;
}
int main() {
    QTemporaryDir dir;
    if (!dir.isValid()) return 1;
    std::string line;
    while (std::getline(std::cin, line)) {
        auto value = run(QJsonDocument::fromJson(QByteArray::fromStdString(line)).object(), dir.path());
        auto encoded = QJsonDocument(QJsonArray{value}).toJson(QJsonDocument::Compact);
        std::cout << encoded.mid(1, encoded.size()-2).toStdString() << '\n';
    }
}
