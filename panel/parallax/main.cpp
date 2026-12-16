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
    parser.addOption(previewOpt);
    parser.addOption(styleOpt);
    parser.process(app);

    const bool previewMode = parser.isSet(previewOpt);
    const QString overrideStyle = parser.value(styleOpt).trimmed().toLower();

    ParallaxBackend backend(previewMode, overrideStyle);

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("parallax"), &backend);
    engine.rootContext()->setContextProperty(QStringLiteral("previewMode"), previewMode);

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(1); },
        Qt::QueuedConnection
    );

    engine.loadFromModule(QStringLiteral("XrealParallax"), QStringLiteral("ParallaxView"));
    if (engine.rootObjects().isEmpty()) {
        return 1;
    }

    auto *win = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    if (!win) {
        return 1;
    }

    if (previewMode) {
        win->resize(960, 540);
        win->show();
        return app.exec();
    }

    // Configure strictly as a click-through LayerBottom surface ONLY on the XREAL monitor.
    auto *ls = LayerShellQt::Window::get(win);
    ls->setLayer(LayerShellQt::Window::LayerBottom);
    ls->setAnchors(LayerShellQt::Window::Anchors(
        LayerShellQt::Window::AnchorTop |
        LayerShellQt::Window::AnchorBottom |
        LayerShellQt::Window::AnchorLeft |
        LayerShellQt::Window::AnchorRight
    ));
    ls->setExclusiveZone(-1);
    ls->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
    ls->setActivateOnShow(false);
    ls->setCloseOnDismissed(false);
    ls->setScope(QStringLiteral("xreal-parallax"));

    win->setFlag(Qt::WindowTransparentForInput, true);
    win->setColor(Qt::transparent);

    auto syncScreenBinding = [&]() {
        QScreen *target = backend.findTargetScreen();
        if (target) {
            if (ls->screen() != target || !win->isVisible()) {
                win->hide();
                win->setScreen(target);
                ls->setScreen(target);
                win->show();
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
