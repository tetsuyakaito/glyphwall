#include "Controller.hpp"
#include "Library.hpp"
#include <QAccessible>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QProcess>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QtTest>

class PickerWindow : public QObject {
    Q_OBJECT
  private slots:
    void previewAndEdit() {
        Controller picker;
        Library library;
        QQmlApplicationEngine engine;
        picker.install(&engine);
        library.install(&engine);
        connect(&library, &Library::selected, &picker, &Controller::choose);
        engine.rootContext()->setContextProperty("library", &library);
        engine.rootContext()->setContextProperty("picker", &picker);
        engine.load(QUrl("qrc:/Main.qml"));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto w = qobject_cast<QQuickWindow*>(engine.rootObjects().first());
        QVERIFY(w);
        QVERIFY(QTest::qWaitForWindowExposed(w));
        auto apply = w->findChild<QQuickItem*>("apply");
        auto settings = w->findChild<QQuickItem*>("settings");
        auto preview = w->findChild<QQuickItem*>("preview");
        QVERIFY(apply && settings && preview);
        auto click = [w](QQuickItem* button) {
            auto point = button->mapToScene(button->boundingRect().center()).toPoint();
            QVERIFY(button->isVisible() && button->isEnabled());
            QVERIFY(QRect(QPoint(), w->size()).contains(point));
            QTest::mouseClick(w, Qt::LeftButton, Qt::NoModifier, point);
        };
        auto dragToRight = [w](QQuickItem* slider) {
            const auto y = slider->height() / 2;
            const auto start = slider->mapToScene(QPointF(slider->width() / 2, y)).toPoint();
            const auto end = slider->mapToScene(QPointF(slider->width() - 2, y)).toPoint();
            QTest::mousePress(w, Qt::LeftButton, Qt::NoModifier, start);
            QTest::mouseMove(w, end, 10);
            QTest::mouseRelease(w, Qt::LeftButton, Qt::NoModifier, end);
        };
        QTemporaryDir root;
        QVERIFY(root.isValid());
        QVERIFY(QDir().mkdir(root.filePath("Vacation")));
        const auto lake = root.filePath("Vacation/Lake.png");
        QImage fixture(30, 20, QImage::Format_RGB32);
        fixture.fill(Qt::cyan);
        QVERIFY(fixture.save(lake));
        QVERIFY(fixture.save(root.filePath("Vacation/Beach.png")));
        QVERIFY(fixture.save(root.filePath("First.png")));
        library.openFolder(QUrl::fromLocalFile(root.path()));
        QTRY_COMPARE(picker.sourceName(), QString("First.png"));
        auto browse = w->findChild<QQuickItem*>("browseFolder");
        auto browser = engine.rootContext()->contextProperty("folderBrowser").value<Library*>();
        QVERIFY(browse && browser);
        click(browse);
        QTRY_COMPARE(browser->count(), 2);
        QTest::keyClick(w, Qt::Key_V);
        QTRY_COMPARE(browser->count(), 1);
        QTest::keyClick(w, Qt::Key_Return);
        QTRY_COMPARE(browser->folder(), root.filePath("Vacation"));
        QTRY_COMPARE(browser->count(), 2);
        QTest::keyClick(w, Qt::Key_Escape);
        QTRY_VERIFY(browser->folder().isEmpty());
        QCOMPARE(picker.sourceName(), QString("First.png"));
        click(browse);
        QTRY_COMPARE(browser->count(), 2);
        QTest::keyClick(w, Qt::Key_V);
        QTest::keyClick(w, Qt::Key_Return);
        QTRY_COMPARE(browser->folder(), root.filePath("Vacation"));
        QTRY_COMPARE(browser->count(), 2);
        QTest::keyClick(w, Qt::Key_L);
        QTRY_COMPARE(browser->count(), 1);
        QTest::keyClick(w, Qt::Key_Return);
        QTRY_COMPARE(browser->current(), 0);
        auto use = w->findChild<QQuickItem*>("useFolder");
        QVERIFY(use);
        click(use);
        QTRY_COMPARE(picker.source(), lake);
        QCOMPARE(library.count(), 2);
        QCOMPARE(library.current(), 1);

        library.openFolder(
            QUrl::fromLocalFile(qEnvironmentVariable("GLYPHFALL_ROOT") + "/examples/media"));
        QTRY_COMPARE(picker.sourceName(), QString("landscape.png"));
        QVERIFY(apply->isEnabled() && !picker.canReplay());
        QCOMPARE(picker.settings()["duration-ms"].toInt(), 5000);
        auto transition = w->findChild<QQuickItem*>("transition");
        auto duration = w->findChild<QQuickItem*>("duration");
        auto cap = w->findChild<QQuickItem*>("maxCols");
        auto fps = w->findChild<QQuickItem*>("fps");
        auto viewport = w->findChild<QQuickItem*>("settingsViewport");
        QVERIFY(transition && duration && cap && fps && viewport);
        auto inViewport = [&](QQuickItem* field) {
            const auto center = field->mapToScene(field->boundingRect().center());
            return field->isVisible() && field->isEnabled() && field->width() > 0 &&
                   QRectF(QPointF(), QSizeF(w->size())).contains(center) &&
                   viewport->mapRectToScene(viewport->boundingRect()).contains(center);
        };
        auto tabTo = [w](QQuickItem* field) {
            for (int i = 0; i < 12 && !field->hasActiveFocus(); ++i)
                QTest::keyClick(w, Qt::Key_Tab);
            return field->hasActiveFocus();
        };
        auto enterDigits = [w](std::initializer_list<Qt::Key> digits) {
            QTest::keyClick(w, Qt::Key_A, Qt::ControlModifier);
            for (auto digit : digits)
                QTest::keyClick(w, digit);
        };

        // Exercise the real keyboard path at the minimum supported window size.
        // Tabbing reveals clipped settings via the same Flickable as a user.
        w->resize(600, 440);
        QTRY_COMPARE(w->size(), QSize(600, 440));
        QTest::keyClick(w, Qt::Key_Comma, Qt::ControlModifier);
        QTRY_VERIFY(settings->property("checked").toBool() && transition->hasActiveFocus());
        QTRY_VERIFY(inViewport(transition));
        auto durationAccess = QAccessible::queryAccessibleInterface(duration);
        QVERIFY(durationAccess);
        QCOMPARE(durationAccess->text(QAccessible::Name), QString("Duration (ms)"));
        QVERIFY(!durationAccess->text(QAccessible::Description).isEmpty());
        QVERIFY(tabTo(duration));
        QTRY_VERIFY(inViewport(duration));
        enterDigits({Qt::Key_4, Qt::Key_3, Qt::Key_2, Qt::Key_1});
        QCOMPARE(picker.settings()["duration-ms"].toInt(), 4321);
        QVERIFY(tabTo(cap));
        QTRY_VERIFY(inViewport(cap));
        QCOMPARE(cap->property("value").toInt(), 200);
        enterDigits({Qt::Key_1, Qt::Key_4, Qt::Key_9});
        QCOMPARE(picker.settings()["max-cols"].toInt(), 149);
        picker.edit("mono", true);
        picker.edit("fit", "contain");
        QVERIFY(tabTo(fps));
        QTRY_VERIFY(inViewport(fps));
        auto expected = picker.settings();
        expected["fps"] = 30;
        enterDigits({Qt::Key_3, Qt::Key_0});
        QCOMPARE(picker.settings(), expected);
        auto mouseRipple = w->findChild<QQuickItem*>("mouseRipple");
        auto radius = w->findChild<QQuickItem*>("rippleRadius");
        auto strength = w->findChild<QQuickItem*>("rippleStrength");
        QVERIFY(mouseRipple && radius && strength);
        QVERIFY(tabTo(mouseRipple));
        QTRY_VERIFY(inViewport(mouseRipple));
        QCOMPARE(picker.settings()["mouse-ripple"].toBool(), false);
        QCOMPARE(picker.settings()["ripple-radius"].toDouble(), 0.14);
        QCOMPARE(picker.settings()["ripple-strength"].toDouble(), 0.035);
        click(mouseRipple);
        QTRY_COMPARE(picker.settings()["mouse-ripple"].toBool(), true);
        QVERIFY(tabTo(radius));
        QTRY_VERIFY(inViewport(radius));
        QVERIFY(radius->isEnabled() && strength->isEnabled());
        dragToRight(radius);
        QTRY_COMPARE(picker.settings()["ripple-radius"].toDouble(), 0.45);
        QVERIFY(tabTo(strength));
        QTRY_VERIFY(inViewport(strength));
        dragToRight(strength);
        QTRY_COMPARE(picker.settings()["ripple-strength"].toDouble(), 0.12);
        QTest::keyClick(w, Qt::Key_Escape);
        QTRY_VERIFY(!settings->property("checked").toBool() && settings->hasActiveFocus());
        QTRY_COMPARE(picker.settings()["duration-ms"].toInt(), 4321);
        QCOMPARE(picker.settings()["max-cols"].toInt(), 149);
        picker.edit("mono", false);
        picker.edit("transition", "none");
        click(preview);
        QTRY_VERIFY_WITH_TIMEOUT(!picker.rendering(), 10000);
        QVERIFY2(apply->isEnabled(), qPrintable(picker.message()));
        auto reference = picker.reference();
        auto frame = picker.frameUrl();
        click(settings);
        QTRY_VERIFY(settings->property("checked").toBool());
        QVERIFY(apply->isEnabled() && apply->isVisible());
        QCOMPARE(picker.reference(), reference);
        QCOMPARE(picker.frameUrl(), frame);
        QTest::keyClick(w, Qt::Key_Escape);
        QTRY_VERIFY(!settings->property("checked").toBool());
        QVERIFY(w->isVisible() && apply->isEnabled());
        picker.edit("mono", true);
        QTRY_VERIFY(apply->isEnabled() && !picker.canReplay());
        QVERIFY(picker.stale());
        QCOMPARE(picker.frameUrl(), frame);
        auto blank = w->findChild<QQuickItem*>("blankHint");
        QVERIFY(blank && !blank->isVisible());
        picker.edit("spaces", true);
        click(preview);
        QTRY_VERIFY_WITH_TIMEOUT(picker.canApply(), 10000);
        QVERIFY(blank->isVisible());
        picker.edit("spaces", false);
        QVERIFY(!blank->isVisible());
        QVERIFY(!QFile::exists(qEnvironmentVariable("XDG_RUNTIME_DIR") + "/starts"));
#ifdef Q_OS_WIN
        // An isolated, empty daemon exercises Stop without attaching a wallpaper.
        QVERIFY(!qEnvironmentVariableIsEmpty("GF_TEST_HOME"));
        auto stop = w->findChild<QQuickItem*>("stopWallpaper");
        QVERIFY(stop && !stop->isVisible());
        QProcess daemon;
        daemon.start(qEnvironmentVariable("GLYPHFALL_CAPTURE"), {"daemon"});
        QVERIFY(daemon.waitForStarted());
        QTRY_VERIFY(stop->isVisible() && stop->isEnabled());
        click(stop);
        QTRY_COMPARE(daemon.state(), QProcess::NotRunning);
        QCOMPARE(daemon.exitStatus(), QProcess::NormalExit);
        QCOMPARE(daemon.exitCode(), 0);
        QTRY_VERIFY(!stop->isVisible() && !picker.online());
        QVERIFY(w->isVisible() && apply->isEnabled());
#endif
    }
};
int main(int argc, char** argv) {
    qputenv("QT_QUICK_BACKEND", "software");
    qputenv("QT_SCALE_FACTOR", "1.25");
    QGuiApplication app(argc, argv);
    QQuickStyle::setStyle("Basic");
    PickerWindow test;
    return QTest::qExec(&test, argc, argv);
}
#include "window.moc"
