// SPDX-License-Identifier: GPL-3.0-or-later
#include "PickerSettingsRust.hpp"
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QQuickItem>
#include <QQuickView>
#include <QQmlContext>
#include <QThread>
#include <iostream>

using namespace gf;
struct Controller {
    struct Context {
        Settings options;
        QString path, msg;
        bool bad = false;
        std::set<std::string> pending;
        void queueEdit(std::string key) { pending.insert(std::move(key)); }
        void invalidate(QString text, bool error = false) { msg = text; bad = error; }
    } state;
    Context* d = &state;
    void edit(QString, QVariant);
};
// Declare Controller inside oracle so the compiler binds the original method body.
namespace oracle { struct Controller : ::Controller { void edit(QString, QVariant); }; }
#include "reference.inc"

QVariant asVariant(const Json& raw) {
    auto doc = QJsonDocument::fromJson(QByteArray::fromStdString(Json{{"v", raw}}.dump()));
    return doc.toVariant().toMap()["v"];
}
QVariantMap asMap(const Json& raw) {
    return QJsonDocument::fromJson(QByteArray::fromStdString(raw.dump())).toVariant().toMap();
}
Json jsonMap(const QVariantMap& map) {
    return Json::parse(QJsonDocument::fromVariant(map).toJson(QJsonDocument::Compact).toStdString());
}
QString str(const Json& value) { return QString::fromStdString(value.get<std::string>()); }

class PickerModel : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap settings READ settings NOTIFY changed)
    Q_PROPERTY(QString liveStatus READ liveStatus CONSTANT)
    Q_PROPERTY(bool online READ online CONSTANT)
    Q_PROPERTY(int autoCols READ autoCols CONSTANT)
    Q_PROPERTY(QStringList outputs READ outputs CONSTANT)
    Q_PROPERTY(QString target READ target NOTIFY changed)
    bool useRust;
    Json config;
    oracle::Controller original;
    QString output;
  public:
    PickerModel(bool rust, Json cfg = Json::object()) : useRust(rust), config(std::move(cfg)) {
        if (!useRust) original.state.options = parseConfig(config);
    }
    QVariantMap settings() const {
        return useRust ? asMap(gf_picker_rust::fields(config)) : oracle::fields(original.state.options);
    }
    QString liveStatus() const { return "Offline · Edit before preview"; }
    bool online() const { return false; }
    int autoCols() const { return 80; }
    QStringList outputs() const { return {"eDP-1", "DP-1"}; }
    QString target() const { return output; }
    bool changedSettings = false;
    QString error;
    std::set<std::string> pending;
    Q_INVOKABLE void edit(const QString& key, const QVariant& value) {
        changedSettings = false;
        error.clear();
        if (useRust) {
            try {
                auto reply = gf_picker_rust::edit(config, key, value);
                changedSettings = reply.at("changed").get<bool>();
                config = reply.at("config");
                if (changedSettings) pending.insert(key.toStdString());
            } catch (const std::exception& e) { error = QString::fromUtf8(e.what()); }
        } else {
            original.state.bad = false;
            const auto before = original.state.options;
            original.edit(key, value);
            changedSettings = before != original.state.options;
            if (original.state.bad) error = original.state.msg;
            pending = original.state.pending;
        }
        if (changedSettings) emit changed();
    }
    gf::Args args(gf::Args a, QString target, bool supportsMax, const std::set<std::string>* only) {
        return useRust ? gf_picker_rust::argsWithSettings(std::move(a), target, config, supportsMax, only)
            : oracle::Selection::withSettings(std::move(a), target, original.state.options, supportsMax, only);
    }
    void clearPending() { pending.clear(); original.state.pending.clear(); }
    Q_INVOKABLE void saveDefaults() {}
    Q_INVOKABLE void setTarget(QString t) { output = std::move(t); emit changed(); }
  signals:
    void changed();
};

static void process() {
    QElapsedTimer clock;
    clock.start();
    while (clock.elapsed() < 60) {
        QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
        QThread::msleep(2);
    }
}
static void key(QWindow& w, int code, Qt::KeyboardModifiers mods = {}, QString text = {}) {
    QKeyEvent press(QEvent::KeyPress, code, mods, text), up(QEvent::KeyRelease, code, mods, text);
    QCoreApplication::sendEvent(&w, &press);
    QCoreApplication::sendEvent(&w, &up);
}
static void type(QQuickView& w, const QString& field, const QString& digits) {
    auto widget = w.rootObject()->findChild<QQuickItem*>(field);
    if (!widget || !widget->isVisible() || !widget->isEnabled())
        throw std::runtime_error("Qt setting is missing/disabled: " + field.toStdString());
    auto editor = widget->property("contentItem").value<QQuickItem*>();
    if (!editor)
        throw std::runtime_error("No Qt editor: " + field.toStdString());
    editor->forceActiveFocus();
    process();
    if (!editor->hasActiveFocus())
        throw std::runtime_error("Cannot focus Qt editor: " + field.toStdString());
    key(w, Qt::Key_A, Qt::ControlModifier, "a");
    for (const auto digit : digits) key(w, Qt::Key_0 + digit.digitValue(), {}, digit);
    process();
}
static Json qtScenario(const QString& panel, bool rust) {
    PickerModel model(rust);
    QQuickView w;
    w.setResizeMode(QQuickView::SizeRootObjectToView);
    w.rootContext()->setContextProperty("picker", &model);
    w.setSource(QUrl::fromLocalFile(panel));
    if (!w.rootObject()) throw std::runtime_error("Cannot load original SettingsPanel.qml");
    w.resize(380, 420);
    w.show();
    w.requestActivate();
    process();
    type(w, "duration", "4321");
    type(w, "maxCols", "149");
    model.edit("mono", true);
    model.edit("fit", "contain");
    const auto before = jsonMap(model.settings());
    if (before.at("duration-ms") != 4321 || before.at("max-cols") != 149)
        throw std::runtime_error("Duration/MaxCols keyboard path failed: " + before.dump());
    model.clearPending();
    type(w, "fps", "30");
    const auto after = jsonMap(model.settings());
    auto exp = before;
    exp["fps"] = 30;
    const auto req = model.args({"adjust"}, "DP-1", true, &model.pending);
    if (after != exp || req != Args{"adjust","--output","DP-1","--fps","30"})
        throw std::runtime_error("FPS reset settings or forwarded unrelated args: " + after.dump());
    return {{"before",before},{"after",after},{"args",req}};
}
int main(int argc, char** argv) {
    QGuiApplication app(argc, argv);
    if (argc == 2) {
        try {
            auto a = qtScenario(QString::fromUtf8(argv[1]), false);
            auto b = qtScenario(QString::fromUtf8(argv[1]), true);
            if (a != b) throw std::runtime_error("Qt original / Rust models differ");
            std::cout << a.dump() << '\n';
        } catch (const std::exception& e) {
            std::cerr << e.what() << '\n';
            return 1;
        }
        return 0;
    }
    std::string line;
    while (std::getline(std::cin, line)) {
        const auto q = Json::parse(line);
        Json result = Json::array();
        for (bool useRust : {false, true}) try {
            PickerModel model(useRust, q.at("config"));
            const auto initial = jsonMap(model.settings());
            model.edit(str(q.at("key")), asVariant(q.at("value")));
            const Json now = jsonMap(model.settings());
            std::set<std::string> selected;
            auto only = q.at("only");
            if (only.is_array()) selected = only.get<std::set<std::string>>();
            if (only == "edits") selected = model.pending;
            auto arg = model.args(q.at("args").get<Args>(), str(q.at("output")),
                                  q.at("supportsMax").get<bool>(), only.is_null() ? nullptr : &selected);
            result.push_back(Json{{"initial",initial},{"fields",now},{"changed",model.changedSettings},
                {"error",model.error.toStdString()},{"pending",model.pending},{"args",arg}});
        } catch (const std::exception& e) {
            result.push_back(Json{{"fatal",e.what()}});
        }
        std::cout << result.dump() << '\n';
    }
}
#include "picker.moc"
