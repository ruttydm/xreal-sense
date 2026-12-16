#include "backend.h"

#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QFont>
#include <QGuiApplication>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>

int main(int argc, char *argv[]) {
    QGuiApplication app(argc, argv);
    QGuiApplication::setApplicationName(QStringLiteral("xreal-panel"));
    QGuiApplication::setApplicationDisplayName(QStringLiteral("XREAL Control Panel"));
    QGuiApplication::setDesktopFileName(QStringLiteral("xreal-panel"));
    QGuiApplication::setOrganizationName(QStringLiteral("xreal-sense"));

    QQuickStyle::setStyle(QStringLiteral("Basic"));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("Control panel for XREAL 1S glasses and xreal-sense"));
    parser.addHelpOption();
    QCommandLineOption tabOpt(
        {QStringLiteral("t"), QStringLiteral("tab")},
        QStringLiteral("Initial tab: optics, profiles, sense, telemetry"),
        QStringLiteral("name"),
        QStringLiteral("optics")
    );
    parser.addOption(tabOpt);
    parser.process(app);

    int initialTab = 0;
    const QString tabName = parser.value(tabOpt).trimmed().toLower();
    if (tabName == QStringLiteral("profiles") || tabName == QStringLiteral("profile")) {
        initialTab = 1;
    } else if (tabName == QStringLiteral("sense") || tabName == QStringLiteral("automation")) {
        initialTab = 2;
    } else if (tabName == QStringLiteral("telemetry") || tabName == QStringLiteral("info")) {
        initialTab = 3;
    }

    Backend backend;
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(QStringLiteral("backend"), &backend);
    engine.rootContext()->setContextProperty(QStringLiteral("initialTab"), initialTab);

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(1); },
        Qt::QueuedConnection
    );

    engine.loadFromModule(QStringLiteral("XrealPanel"), QStringLiteral("Main"));
    if (engine.rootObjects().isEmpty()) {
        return 1;
    }

    return app.exec();
}
