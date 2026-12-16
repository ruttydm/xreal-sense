#include "parallax_backend.h"

#include <LayerShellQt/Window>
#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickWindow>
#include <QScreen>
#include <QTimer>

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("xreal-parallax"));
    QGuiApplication::setOrganizationName(QStringLiteral("xreal-sense"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Head-tracked 3D parallax desktop layer for XREAL glasses"));
    parser.addHelpOption();
    QCommandLineOption previewOpt(
        QStringLiteral("preview"),
        QStringLiteral("Run in a normal preview window instead of wlr-layer-shell (for visual testing)")
    );
    QCommandLineOption styleOpt(
        QStringLiteral("visual"),
        QStringLiteral("Override visual style: wallpaper, wallpaper_grid, void_stars, cyber_grid"),
        QStringLiteral("name")
    );
    QCommandLineOption stereoOpt(
        QStringLiteral("stereo-test"),
        QStringLiteral("Launch interactive Full-SBS (3840x1080) binocular 3D verification overlay on XREAL")
    );
    QCommandLineOption timeoutOpt(
        QStringLiteral("timeout"),
        QStringLiteral("Auto-exit timeout in seconds for --stereo-test (default 180, 0 disables)"),
        QStringLiteral("secs"),
        QStringLiteral("180")
    );
    parser.addOption(previewOpt);
    parser.addOption(styleOpt);
    parser.addOption(stereoOpt);
    parser.addOption(timeoutOpt);
    parser.process(app);

    const bool previewMode = parser.isSet(previewOpt);
    const bool stereoTest = parser.isSet(stereoOpt);
    const int stereoTimeout = qMax(0, parser.value(timeoutOpt).toInt());
    const QString overrideStyle = parser.value(styleOpt).trimmed().toLower();

    ParallaxBackend backend(previewMode, overrideStyle);

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("parallax"), &backend);
    engine.rootContext()->setContextProperty(QStringLiteral("previewMode"), previewMode);
    engine.rootContext()->setContextProperty(QStringLiteral("stereoTimeoutSecs"), stereoTimeout);

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(1); },
        Qt::QueuedConnection
    );

    engine.loadFromModule(
        QStringLiteral("XrealParallax"),
        stereoTest ? QStringLiteral("StereoTestView") : QStringLiteral("ParallaxView")
    );
    if (engine.rootObjects().isEmpty()) {
        return 1;
    }

    auto *win = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    if (!win) {
        return 1;
    }

    if (previewMode) {
        win->resize(stereoTest ? 1280 : 960, stereoTest ? 360 : 540);
        win->show();
        return app.exec();
    }

    // Configure strictly as a LayerShell surface ONLY on the XREAL monitor.
    auto *ls = LayerShellQt::Window::get(win);
    ls->setLayer(stereoTest ? LayerShellQt::Window::LayerOverlay : LayerShellQt::Window::LayerBottom);
    ls->setAnchors(LayerShellQt::Window::Anchors(
        LayerShellQt::Window::AnchorTop |
        LayerShellQt::Window::AnchorBottom |
        LayerShellQt::Window::AnchorLeft |
        LayerShellQt::Window::AnchorRight
    ));
    ls->setExclusiveZone(-1);
    ls->setKeyboardInteractivity(
        stereoTest
            ? LayerShellQt::Window::KeyboardInteractivityExclusive
            : LayerShellQt::Window::KeyboardInteractivityNone
    );
    ls->setActivateOnShow(stereoTest);
    ls->setCloseOnDismissed(stereoTest);
    ls->setScope(stereoTest ? QStringLiteral("xreal-stereo-test") : QStringLiteral("xreal-parallax"));

    if (!stereoTest) {
        win->setFlag(Qt::WindowTransparentForInput, true);
        win->setColor(Qt::transparent);
    } else {
        win->setColor(Qt::black);
    }

    auto syncScreenBinding = [&]() {
        QScreen *target = backend.findTargetScreen();
        if (target) {
            if (ls->screen() != target || !win->isVisible()) {
                win->hide();
                win->setScreen(target);
                ls->setScreen(target);
                win->show();
                if (stereoTest) {
                    win->requestActivate();
                }
            }
        } else if (win->isVisible()) {
            win->hide();
        }
    };

    QObject::connect(&backend, &ParallaxBackend::monitorChanged, &app, syncScreenBinding);
    QObject::connect(&app, &QGuiApplication::screenAdded, &app, [syncScreenBinding](QScreen *) {
        QTimer::singleShot(150, syncScreenBinding);
    });
    QObject::connect(&app, &QGuiApplication::screenRemoved, &app, [syncScreenBinding](QScreen *) {
        QTimer::singleShot(50, syncScreenBinding);
    });

    // Initial bind attempt (plus a brief retry after hyprctl monitors resolves)
    syncScreenBinding();
    QTimer::singleShot(250, &app, syncScreenBinding);

    return app.exec();
}
