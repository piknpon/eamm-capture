#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QFileInfo>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQuickWindow>
#include <QScreen>

#include <cstdio>
#include <memory>
#include <string_view>
#include <vector>

#include "CaptureController.h"
#include "CaptureImageProvider.h"
#include "capture_ffi.h"

namespace {
struct EngineDeleter {
    void operator()(CaptureEngineHandle* ptr) const { capture_engine_destroy(ptr); }
};
} // namespace

int main(int argc, char* argv[]) {
    capture_init_logging();

    // Headless fast paths before spinning up a Wayland GUI connection:
    //   eamm-capture stop
    //   eamm-capture _record-worker <json>
    if (argc >= 2 && std::string_view(argv[1]) == "stop") {
        char* errPtr = nullptr;
        std::unique_ptr<CaptureEngineHandle, EngineDeleter> engine(capture_engine_create(&errPtr));
        if (!engine) {
            if (errPtr) {
                std::fprintf(stderr, "eamm-capture: %s\n", errPtr);
                capture_string_free(errPtr);
            }
            return 1;
        }
        char* stopErr = nullptr;
        const int res = capture_stop_recording(engine.get(), &stopErr);
        if (res < 0) {
            if (stopErr) {
                std::fprintf(stderr, "eamm-capture: %s\n", stopErr);
                capture_string_free(stopErr);
            }
            return 1;
        }
        return 0;
    }

    if (argc >= 3 && std::string_view(argv[1]) == "_record-worker") {
        char* errPtr = nullptr;
        std::unique_ptr<CaptureEngineHandle, EngineDeleter> engine(capture_engine_create(&errPtr));
        if (!engine) {
            if (errPtr) {
                capture_string_free(errPtr);
            }
            return 1;
        }
        char* recErr = nullptr;
        char* saved = capture_run_record_worker(engine.get(), argv[2], &recErr);
        if (!saved) {
            if (recErr) {
                std::fprintf(stderr, "eamm-capture record worker: %s\n", recErr);
                capture_string_free(recErr);
            }
            return 1;
        }
        capture_string_free(saved);
        return 0;
    }

    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("eamm-capture"));
    QGuiApplication::setApplicationVersion(QStringLiteral("0.1.0"));
    QGuiApplication::setDesktopFileName(QStringLiteral("eamm-capture"));

    QCommandLineParser parser;
    parser.setApplicationDescription(
        QStringLiteral("Eamm Capture — Native Rust + Qt6/QML screenshot, image editor, OCR & recording")
    );
    parser.addHelpOption();
    parser.addVersionOption();
    parser.addPositionalArgument(
        QStringLiteral("mode"),
        QStringLiteral("Mode: region | window | fullscreen | record | stop | ocr | edit"),
        QStringLiteral("[region|window|fullscreen|record|stop|ocr|edit]")
    );
    parser.addPositionalArgument(
        QStringLiteral("target"),
        QStringLiteral("Optional image path when mode is 'edit'"),
        QStringLiteral("[image-path]")
    );
    QCommandLineOption directOpt(QStringLiteral("direct"), QStringLiteral("Capture fullscreen directly"));
    QCommandLineOption hdrOpt(QStringLiteral("hdr"), QStringLiteral("Enable HDR capture/tonemap"));
    QCommandLineOption audioOpt(QStringLiteral("audio"), QStringLiteral("Record system audio"));
    QCommandLineOption fmtOpt(QStringLiteral("format"), QStringLiteral("Format: mp4|gif|apng|webp"), QStringLiteral("fmt"), QStringLiteral("mp4"));
    QCommandLineOption durOpt(QStringLiteral("duration"), QStringLiteral("Recording duration limit in seconds"), QStringLiteral("sec"), QStringLiteral("0"));
    parser.addOption(directOpt);
    parser.addOption(hdrOpt);
    parser.addOption(audioOpt);
    parser.addOption(fmtOpt);
    parser.addOption(durOpt);
    parser.process(app);

    QString actionMode = QStringLiteral("photo");
    QString targetMode = QStringLiteral("region");
    bool editFileMode = false;
    QString editFilePath;

    const QStringList args = parser.positionalArguments();
    if (!args.isEmpty()) {
        const QString req = args.first().trimmed().toLower();
        if (req == QLatin1String("window")) {
            targetMode = QStringLiteral("window");
        } else if (req == QLatin1String("fullscreen") || req == QLatin1String("screen")) {
            targetMode = QStringLiteral("screen");
        } else if (req == QLatin1String("record")) {
            actionMode = QStringLiteral("record");
            targetMode = QStringLiteral("region");
        } else if (req == QLatin1String("ocr")) {
            actionMode = QStringLiteral("ocr");
            targetMode = QStringLiteral("region");
        } else if (req == QLatin1String("edit") && args.size() >= 2) {
            editFileMode = true;
            editFilePath = args.at(1);
        } else if (QFileInfo::exists(args.first())) {
            // Convenience: `eamm-capture /path/to/image.png` opens the 1:1 editor directly!
            editFileMode = true;
            editFilePath = args.first();
        }
    }

    char* errPtr = nullptr;
    std::unique_ptr<CaptureEngineHandle, EngineDeleter> engine(capture_engine_create(&errPtr));
    if (!engine) {
        if (errPtr) {
            std::fprintf(stderr, "eamm-capture: %s\n", errPtr);
            capture_string_free(errPtr);
        } else {
            std::fprintf(stderr, "eamm-capture: failed to initialize engine\n");
        }
        return 1;
    }

    // Fast headless path: eamm-capture fullscreen --direct
    if (!editFileMode && targetMode == QLatin1String("screen") && parser.isSet(directOpt)) {
        char* directErr = nullptr;
        char* saved = capture_fullscreen_direct(engine.get(), &directErr);
        if (!saved) {
            if (directErr) {
                std::fprintf(stderr, "eamm-capture: %s\n", directErr);
                capture_string_free(directErr);
            }
            return 1;
        }
        std::printf("%s\n", saved);
        capture_string_free(saved);
        return 0;
    }

    CaptureController controller(engine.get(), actionMode, targetMode);
    if (parser.isSet(hdrOpt)) {
        controller.setHdrEnabled(true);
    }
    if (parser.isSet(audioOpt)) {
        controller.setRecAudio(true);
    }
    if (parser.isSet(fmtOpt)) {
        controller.setRecFormat(parser.value(fmtOpt).trimmed().toLower());
    }
    if (parser.isSet(durOpt)) {
        controller.setRecDuration(parser.value(durOpt).toInt());
    }

    QQmlApplicationEngine qmlEngine;
    qmlEngine.addImageProvider(QStringLiteral("capture"), new CaptureImageProvider(engine.get()));
    qmlEngine.rootContext()->setContextProperty(QStringLiteral("CaptureCtrl"), &controller);

    // Direct 1:1 Image File Editor path: `eamm-capture edit <file>` (e.g. launched from eamm-vium-vium)
    if (editFileMode) {
        if (!controller.openEditorFromFile(editFilePath)) {
            std::fprintf(stderr, "eamm-capture: %s\n", qPrintable(controller.statusMessage()));
            return 1;
        }
        const QUrl editorUrl(QStringLiteral("qrc:/qt/qml/EammCapture/qml/EditorWindow.qml"));
        QQmlComponent edComp(&qmlEngine, editorUrl);
        if (edComp.isError()) {
            for (const QQmlError& err : edComp.errors()) {
                std::fprintf(stderr, "eamm-capture Editor QML error: %s\n", qPrintable(err.toString()));
            }
            return 1;
        }
        std::unique_ptr<QObject> edObj(edComp.create());
        if (auto* edWin = qobject_cast<QQuickWindow*>(edObj.get())) {
            edWin->show();
            edWin->requestActivate();
        }
        return app.exec();
    }

    if (!controller.freezeScreens()) {
        std::fprintf(stderr, "eamm-capture: %s\n", qPrintable(controller.statusMessage()));
        return 1;
    }

    const QUrl overlayUrl(QStringLiteral("qrc:/qt/qml/EammCapture/qml/OverlayWindow.qml"));
    QQmlComponent component(&qmlEngine, overlayUrl);
    if (component.isError()) {
        for (const QQmlError& err : component.errors()) {
            std::fprintf(stderr, "eamm-capture QML error: %s\n", qPrintable(err.toString()));
        }
        return 1;
    }

    const QList<QScreen*> screens = QGuiApplication::screens();
    std::vector<QObject*> overlayWindows;
    overlayWindows.reserve(static_cast<size_t>(screens.size()));
    std::unique_ptr<QObject> editorWindow;

    // Prevent Qt from quitting when overlay windows close during transition to EditorWindow
    QGuiApplication::setQuitOnLastWindowClosed(false);

    QObject::connect(
        &controller,
        &CaptureController::editorRequested,
        &app,
        [&]() {
            const QUrl editorUrl(QStringLiteral("qrc:/qt/qml/EammCapture/qml/EditorWindow.qml"));
            QQmlComponent edComp(&qmlEngine, editorUrl);
            if (edComp.isError()) {
                for (const QQmlError& err : edComp.errors()) {
                    std::fprintf(stderr, "eamm-capture Editor QML error: %s\n", qPrintable(err.toString()));
                }
                QCoreApplication::quit();
                return;
            }

            editorWindow.reset(edComp.create());
            if (auto* edWin = qobject_cast<QQuickWindow*>(editorWindow.get())) {
                QObject::connect(edWin, &QQuickWindow::closing, &app, []() {
                    QCoreApplication::quit();
                });
                edWin->show();
                edWin->requestActivate();
            }

            // Safely hide & schedule deletion of overlay windows after EditorWindow is visible
            for (QObject* obj : overlayWindows) {
                if (auto* w = qobject_cast<QQuickWindow*>(obj)) {
                    w->hide();
                }
                if (obj) {
                    obj->deleteLater();
                }
            }
            overlayWindows.clear();
        },
        Qt::QueuedConnection
    );

    for (QScreen* screen : screens) {
        const QRect geom = screen->geometry();
        const QVariantMap props{
            {QStringLiteral("outputName"), screen->name()},
            {QStringLiteral("outputX"), geom.x()},
            {QStringLiteral("outputY"), geom.y()},
            {QStringLiteral("outputW"), geom.width()},
            {QStringLiteral("outputH"), geom.height()},
            {QStringLiteral("outputScale"), screen->devicePixelRatio()},
            {QStringLiteral("isPrimary"), screen == QGuiApplication::primaryScreen()},
        };

        QObject* obj = component.createWithInitialProperties(props);
        if (!obj) {
            continue;
        }
        if (auto* win = qobject_cast<QQuickWindow*>(obj)) {
            win->setScreen(screen);
            win->setGeometry(geom);
            win->showFullScreen();
            if (screen == QGuiApplication::primaryScreen()) {
                win->requestActivate();
            }
        }
        overlayWindows.push_back(obj);
    }

    if (overlayWindows.empty()) {
        return 1;
    }

    const int rc = app.exec();
    for (QObject* obj : overlayWindows) {
        delete obj;
    }
    return rc;
}
