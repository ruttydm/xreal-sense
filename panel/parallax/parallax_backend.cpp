#include "parallax_backend.h"

#include <QDir>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QVariantMap>
#include <QtMath>
#include <cmath>
#include <unistd.h>

namespace {

QString senseSocketPath() {
    const QString rt = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!rt.isEmpty()) {
        return rt + QStringLiteral("/xreal-sense.sock");
    }
    return QStringLiteral("/tmp/xreal-sense-%1.sock").arg(static_cast<qulonglong>(geteuid()));
}

QString hyprSocket2Path() {
    const QString rt = qEnvironmentVariable("XDG_RUNTIME_DIR");
    const QString sig = qEnvironmentVariable("HYPRLAND_INSTANCE_SIGNATURE");
    if (rt.isEmpty() || sig.isEmpty()) {
        return QString();
    }
    return QStringLiteral("%1/hypr/%2/.socket2.sock").arg(rt, sig);
}

} // namespace

ParallaxBackend::ParallaxBackend(bool previewMode, const QString &overrideStyle, QObject *parent)
    : QObject(parent), m_previewMode(previewMode), m_overrideStyle(overrideStyle) {
    loadThemeAndWallpaper();
    setupWatchers();

    connect(&m_cfgProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseConfigJson(m_cfgProc.readAllStandardOutput());
                }
            });

    // Chained async monitor + clients fetch (event-driven, zero polling)
    connect(&m_monProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code != 0) {
                    return;
                }
                m_lastMonOut = m_monProc.readAllStandardOutput();
                if (m_clientsProc.state() == QProcess::NotRunning) {
                    m_clientsProc.start(QStringLiteral("hyprctl"), {QStringLiteral("clients"), QStringLiteral("-j")});
                }
            });
    connect(&m_clientsProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseHyprSnapshot(m_lastMonOut, m_clientsProc.readAllStandardOutput());
                }
            });

    m_hyprDebounce.setSingleShot(true);
    m_hyprDebounce.setInterval(35);
    connect(&m_hyprDebounce, &QTimer::timeout, this, &ParallaxBackend::refreshHyprlandWindows);

    // xreal-sense Unix socket (60 Hz smooth IMU stream)
    m_senseReconnect.setSingleShot(true);
    m_senseReconnect.setInterval(1200);
    connect(&m_senseReconnect, &QTimer::timeout, this, &ParallaxBackend::connectSenseSocket);

    connect(&m_senseSocket, &QLocalSocket::connected, this, [this]() {
        m_senseBuf.clear();
        m_senseSocket.write("{\"cmd\":\"subscribe\",\"rate_hz\":60,\"events_only\":false}\n");
    });
    connect(&m_senseSocket, &QLocalSocket::disconnected, this, [this]() {
        m_active = false;
        emit poseChanged();
        m_senseReconnect.start();
    });
    connect(&m_senseSocket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        if (!m_senseReconnect.isActive()) {
            m_senseReconnect.start();
        }
    });
    connect(&m_senseSocket, &QLocalSocket::readyRead, this, [this]() {
        m_senseBuf.append(m_senseSocket.readAll());
        int nl = -1;
        while ((nl = m_senseBuf.indexOf('\n')) >= 0) {
            const QByteArray line = m_senseBuf.left(nl).trimmed();
            m_senseBuf.remove(0, nl + 1);
            if (!line.isEmpty()) {
                handleSenseLine(line);
            }
        }
    });

    // Hyprland socket2 for zero-poll window geometry updates
    connect(&m_hyprSocket, &QLocalSocket::readyRead, this, [this]() {
        m_hyprBuf.append(m_hyprSocket.readAll());
        int nl = -1;
        while ((nl = m_hyprBuf.indexOf('\n')) >= 0) {
            const QByteArray line = m_hyprBuf.left(nl).trimmed();
            m_hyprBuf.remove(0, nl + 1);
            if (!line.isEmpty()) {
                handleHyprLine(line);
            }
        }
    });

    // Calm ~30 FPS animation clock (auto-stops when animate=false, style=wallpaper, or not worn)
    m_animTimer.setInterval(33);
    connect(&m_animTimer, &QTimer::timeout, this, [this]() {
        const double dt = qBound(0.005, m_animClock.restart() / 1000.0, 0.1);
        m_animPhase += dt * m_animationSpeed;
        if (m_animPhase > 10000.0) {
            m_animPhase = std::fmod(m_animPhase, 10000.0);
        }
        emit animChanged();
    });

    refreshConfig();
    if (m_previewMode) {
        populatePreviewDemo();
    } else {
        connectSenseSocket();
        connectHyprSocket();
        refreshHyprlandWindows();
    }
    syncAnimTimer();
}

ParallaxBackend::~ParallaxBackend() {
    auto stopProc = [](QProcess &p) {
        if (p.state() != QProcess::NotRunning) {
            p.terminate();
            if (!p.waitForFinished(250)) {
                p.kill();
                p.waitForFinished(150);
            }
        }
    };
    stopProc(m_cfgProc);
    stopProc(m_monProc);
    stopProc(m_clientsProc);
}

void ParallaxBackend::populatePreviewDemo() {
    if (!m_overrideStyle.isEmpty()) {
        m_style = m_overrideStyle;
    }
    m_active = true;
    m_smoothX = 0.42;
    m_smoothY = -0.22;
    m_smoothRoll = -2.5;
    m_tileShadows = true;

    // Sample tiled + floating layout rects for visual verification
    QVariantList demo;
    QVariantMap left;
    left[QStringLiteral("x")] = 24;
    left[QStringLiteral("y")] = 44;
    left[QStringLiteral("w")] = 440;
    left[QStringLiteral("h")] = 460;
    left[QStringLiteral("active")] = false;
    left[QStringLiteral("floating")] = false;
    demo.append(left);

    QVariantMap right;
    right[QStringLiteral("x")] = 480;
    right[QStringLiteral("y")] = 44;
    right[QStringLiteral("w")] = 456;
    right[QStringLiteral("h")] = 460;
    right[QStringLiteral("active")] = true;
    right[QStringLiteral("floating")] = false;
    demo.append(right);

    m_windowRects = demo;
    m_animPhase = 0.35;
    emit configChanged();
    emit poseChanged();
    emit windowsChanged();
    syncAnimTimer();
}

void ParallaxBackend::syncAnimTimer() {
    const bool needsAnim = m_animate && m_active && m_style != QStringLiteral("wallpaper");
    if (needsAnim && !m_animTimer.isActive()) {
        m_animClock.start();
        m_animTimer.start();
    } else if (!needsAnim && m_animTimer.isActive()) {
        m_animTimer.stop();
    }
}

void ParallaxBackend::loadThemeAndWallpaper() {
    const QString bgLink = QDir::homePath() + QStringLiteral("/.local/state/omarchy/current/background");
    QFileInfo fi(bgLink);
    if (fi.exists()) {
        const QString resolved = fi.canonicalFilePath().isEmpty() ? fi.absoluteFilePath() : fi.canonicalFilePath();
        m_wallpaperUrl = QUrl::fromLocalFile(resolved);
        m_wallpaperRev++;
    }

    QProcess proc;
    proc.start(QStringLiteral("omarchy"), {QStringLiteral("theme"), QStringLiteral("color"), QStringLiteral("--all")});
    if (proc.waitForFinished(1000) && proc.exitCode() == 0) {
        QHash<QString, QString> map;
        const QList<QByteArray> lines = proc.readAllStandardOutput().split('\n');
        for (const QByteArray &raw : lines) {
            const QList<QByteArray> parts = raw.trimmed().split('\t');
            if (parts.size() >= 2) {
                map.insert(QString::fromUtf8(parts[0]).trimmed(), QString::fromUtf8(parts[1]).trimmed());
            }
        }
        auto pick = [&](const QString &key, const QColor &fb) -> QColor {
            const QString val = map.value(key);
            return (!val.isEmpty() && QColor::isValidColorName(val)) ? QColor(val) : fb;
        };
        m_bgColor = pick(QStringLiteral("dark_background"), pick(QStringLiteral("background"), m_bgColor));
        m_accentColor = pick(QStringLiteral("accent"), m_accentColor);
        m_cyanColor = pick(QStringLiteral("cyan"), m_cyanColor);
        m_fgColor = pick(QStringLiteral("foreground"), m_fgColor);
    }

    emit themeChanged();
}

void ParallaxBackend::setupWatchers() {
    const QString curDir = QDir::homePath() + QStringLiteral("/.local/state/omarchy/current");
    if (QFileInfo::exists(curDir)) {
        m_watcher.addPath(curDir);
    }
    connect(&m_watcher, &QFileSystemWatcher::directoryChanged, this, [this]() {
        loadThemeAndWallpaper();
    });
    connect(&m_watcher, &QFileSystemWatcher::fileChanged, this, [this]() {
        loadThemeAndWallpaper();
    });
}

void ParallaxBackend::refreshConfig() {
    if (m_cfgProc.state() != QProcess::NotRunning) {
        return;
    }
    m_cfgProc.start(QStringLiteral("xreal-sense"), {QStringLiteral("config"), QStringLiteral("get"), QStringLiteral("--json")});
}

void ParallaxBackend::parseConfigJson(const QByteArray &data) {
    const QJsonDocument doc = QJsonDocument::fromJson(data);
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject p = doc.object().value(QStringLiteral("parallax")).toObject();
    if (!p.isEmpty()) {
        if (m_overrideStyle.isEmpty()) {
            m_style = p.value(QStringLiteral("style")).toString(QStringLiteral("wallpaper"));
        }
        m_tracking = p.value(QStringLiteral("tracking")).toString(QStringLiteral("spring"));
        m_strength = qBound(0.2, p.value(QStringLiteral("strength")).toDouble(1.0), 2.0);
        m_tileShadows = p.value(QStringLiteral("tile_shadows")).toBool(true);
        m_invert = p.value(QStringLiteral("invert")).toBool(false);
        m_animate = p.value(QStringLiteral("animate")).toBool(true);
        m_animationSpeed = qBound(0.1, p.value(QStringLiteral("animation_speed")).toDouble(0.5), 2.0);
        emit configChanged();
        syncAnimTimer();
        if (!m_previewMode) {
            refreshHyprlandWindows();
        }
    }
}

void ParallaxBackend::connectSenseSocket() {
    if (m_senseSocket.state() == QLocalSocket::ConnectedState ||
        m_senseSocket.state() == QLocalSocket::ConnectingState) {
        return;
    }
    m_senseSocket.connectToServer(senseSocketPath());
}

void ParallaxBackend::connectHyprSocket() {
    const QString path = hyprSocket2Path();
    if (path.isEmpty()) {
        return;
    }
    m_hyprSocket.connectToServer(path);
}

void ParallaxBackend::handleHyprLine(const QByteArray &line) {
    const int sep = line.indexOf(">>");
    if (sep <= 0) {
        return;
    }
    const QByteArray evt = line.left(sep);
    if (evt == "openwindow" || evt == "closewindow" || evt == "movewindow" ||
        evt == "movewindowv2" || evt == "activewindow" || evt == "activewindowv2" ||
        evt == "workspace" || evt == "workspacev2" || evt == "focusedmon" ||
        evt == "focusedmonv2" || evt == "changefloatingmode" || evt == "fullscreen" ||
        evt == "monitoradded" || evt == "monitorremoved" || evt == "configreloaded") {
        m_hyprDebounce.start();
    }
}

void ParallaxBackend::refreshHyprlandWindows() {
    if (m_monProc.state() != QProcess::NotRunning) {
        return;
    }
    m_monProc.start(QStringLiteral("hyprctl"), {QStringLiteral("monitors"), QStringLiteral("-j")});
}

void ParallaxBackend::parseHyprSnapshot(const QByteArray &monData, const QByteArray &clientsData) {
    const QJsonDocument monDoc = QJsonDocument::fromJson(monData);
    if (!monDoc.isArray()) {
        return;
    }

    QString foundName;
    int foundId = -1;
    double foundX = 0.0;
    double foundY = 0.0;
    int activeWs = -1;

    for (const QJsonValue &val : monDoc.array()) {
        const QJsonObject m = val.toObject();
        const QString desc = m.value(QStringLiteral("description")).toString();
        if (desc.contains(QStringLiteral("XREAL"), Qt::CaseInsensitive) ||
            desc.contains(QStringLiteral("Nreal"), Qt::CaseInsensitive)) {
            foundName = m.value(QStringLiteral("name")).toString();
            foundId = m.value(QStringLiteral("id")).toInt(-1);
            foundX = m.value(QStringLiteral("x")).toDouble(0.0);
            foundY = m.value(QStringLiteral("y")).toDouble(0.0);
            activeWs = m.value(QStringLiteral("activeWorkspace")).toObject().value(QStringLiteral("id")).toInt(-1);
            break;
        }
    }

    const bool monChanged = (foundName != m_monName);
    m_monName = foundName;
    m_monId = foundId;
    m_monX = foundX;
    m_monY = foundY;
    m_activeWsId = activeWs;
    if (monChanged) {
        emit monitorChanged();
    }

    QVariantList rects;
    if (!m_tileShadows || m_monId < 0 || m_activeWsId < 0) {
        if (!m_windowRects.isEmpty()) {
            m_windowRects.clear();
            emit windowsChanged();
        }
        return;
    }

    const QJsonDocument cDoc = QJsonDocument::fromJson(clientsData);
    if (!cDoc.isArray()) {
        return;
    }

    // Track focused window address (smallest focusHistoryID == 0)
    for (const QJsonValue &val : cDoc.array()) {
        const QJsonObject c = val.toObject();
        if (!c.value(QStringLiteral("mapped")).toBool(false) || c.value(QStringLiteral("hidden")).toBool(false)) {
            continue;
        }
        if (c.value(QStringLiteral("monitor")).toInt(-1) != m_monId) {
            continue;
        }
        const int wsId = c.value(QStringLiteral("workspace")).toObject().value(QStringLiteral("id")).toInt(-999);
        if (wsId != m_activeWsId) {
            continue;
        }
        const QJsonArray at = c.value(QStringLiteral("at")).toArray();
        const QJsonArray sz = c.value(QStringLiteral("size")).toArray();
        if (at.size() < 2 || sz.size() < 2) {
            continue;
        }
        const double w = sz[0].toDouble();
        const double h = sz[1].toDouble();
        if (w < 40.0 || h < 40.0) {
            continue;
        }
        QVariantMap item;
        item.insert(QStringLiteral("x"), at[0].toDouble() - m_monX);
        item.insert(QStringLiteral("y"), at[1].toDouble() - m_monY);
        item.insert(QStringLiteral("w"), w);
        item.insert(QStringLiteral("h"), h);
        item.insert(QStringLiteral("floating"), c.value(QStringLiteral("floating")).toBool(false));
        item.insert(QStringLiteral("active"), c.value(QStringLiteral("focusHistoryID")).toInt(99) == 0);
        rects.append(item);
    }

    m_windowRects = rects;
    emit windowsChanged();
}

QScreen *ParallaxBackend::findTargetScreen() const {
    const QList<QScreen *> screens = QGuiApplication::screens();
    if (!m_monName.isEmpty()) {
        for (QScreen *s : screens) {
            if (s->name() == m_monName) {
                return s;
            }
        }
    }
    for (QScreen *s : screens) {
        const QString combined = s->manufacturer() + QLatin1Char(' ') + s->model() + QLatin1Char(' ') + s->name();
        if (combined.contains(QStringLiteral("XREAL"), Qt::CaseInsensitive) ||
            combined.contains(QStringLiteral("Nreal"), Qt::CaseInsensitive)) {
            return s;
        }
    }
    return nullptr;
}

void ParallaxBackend::handleSenseLine(const QByteArray &line) {
    QJsonParseError err;
    const QJsonDocument doc = QJsonDocument::fromJson(line, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        return;
    }
    const QJsonObject obj = doc.object();
    const QString type = obj.value(QStringLiteral("type")).toString();

    if (type == QStringLiteral("event")) {
        const QString evt = obj.value(QStringLiteral("event")).toString();
        if (evt == QStringLiteral("config_reloaded")) {
            refreshConfig();
        } else if (evt == QStringLiteral("recentered")) {
            m_springYaw = 0.0;
            m_springPitch = 0.0;
        } else if (evt == QStringLiteral("connected") || evt == QStringLiteral("disconnected")) {
            m_hyprDebounce.start();
        }
        return;
    }

    if (type != QStringLiteral("state")) {
        return;
    }

    m_connected = obj.value(QStringLiteral("connected")).toBool(false);
    m_worn = obj.value(QStringLiteral("worn")).toObject().value(QStringLiteral("worn")).toBool(false);
    const bool prevActive = m_active;
    m_active = m_connected && m_worn;
    if (prevActive != m_active) {
        syncAnimTimer();
    }

    double dt = 1.0 / 60.0;
    if (m_hasPoseClock) {
        dt = qBound(0.002, m_poseClock.restart() / 1000.0, 0.1);
    } else {
        m_poseClock.start();
        m_hasPoseClock = true;
    }

    double targetX = 0.0;
    double targetY = 0.0;
    double targetRoll = 0.0;

    if (m_active) {
        const QJsonObject pose = obj.value(QStringLiteral("pose")).toObject();
        const QJsonObject rel = pose.value(QStringLiteral("relative_deg")).toObject();
        const QJsonArray gyro = pose.value(QStringLiteral("gyro_rad_s")).toArray();

        const double relYaw = rel.value(QStringLiteral("yaw")).toDouble(0.0);
        const double relPitch = rel.value(QStringLiteral("pitch")).toDouble(0.0);
        const double relRoll = rel.value(QStringLiteral("roll")).toDouble(0.0);

        if (m_tracking == QStringLiteral("anchor")) {
            // Direct relative angle mapping with smooth tanh soft-clamping
            targetX = std::tanh(relYaw / 18.0);
            targetY = std::tanh(relPitch / 13.0);
            targetRoll = qBound(-6.0, relRoll * 0.25, 6.0);
        } else {
            // Drift-free spring high-pass integrator: responds immediately to every head turn
            // and elastically glides back toward center (tau = 3.5s) with zero cumulative drift.
            const double gxDeg = (gyro.size() >= 1 ? gyro[0].toDouble() : 0.0) * 57.2957795;
            const double gyDeg = (gyro.size() >= 2 ? gyro[1].toDouble() : 0.0) * 57.2957795;
            const double decay = std::exp(-dt / 3.5);
            m_springYaw = m_springYaw * decay + gyDeg * dt;
            m_springPitch = m_springPitch * decay + gxDeg * dt;

            targetX = std::tanh(m_springYaw / 14.0);
            targetY = std::tanh(m_springPitch / 10.0);
            targetRoll = qBound(-5.0, relRoll * 0.18, 5.0);
        }
    } else {
        // Gently settle back to neutral when resting/disconnected
        const double decay = std::exp(-dt / 0.8);
        m_springYaw *= decay;
        m_springPitch *= decay;
    }

    const double sign = m_invert ? -1.0 : 1.0;
    targetX *= sign;
    targetY *= sign;

    // Smooth velvet EMA (~25 ms settling)
    const double alpha = 1.0 - std::exp(-dt / 0.045);
    const double nextX = m_smoothX + (targetX - m_smoothX) * alpha;
    const double nextY = m_smoothY + (targetY - m_smoothY) * alpha;
    const double nextRoll = m_smoothRoll + (targetRoll - m_smoothRoll) * alpha;

    if (std::abs(nextX - m_smoothX) > 0.0004 ||
        std::abs(nextY - m_smoothY) > 0.0004 ||
        std::abs(nextRoll - m_smoothRoll) > 0.01) {
        m_smoothX = nextX;
        m_smoothY = nextY;
        m_smoothRoll = nextRoll;
        emit poseChanged();
    }
}
