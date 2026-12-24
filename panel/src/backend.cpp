#include "backend.h"

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QStandardPaths>
#include <QtMath>
#include <unistd.h>

namespace {

QString defaultSocketPath() {
    const QString rt = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (!rt.isEmpty()) {
        return rt + QStringLiteral("/xreal-sense.sock");
    }
    return QStringLiteral("/tmp/xreal-sense-%1.sock").arg(static_cast<qulonglong>(geteuid()));
}

QColor blendColor(const QColor &a, const QColor &b, double t) {
    return QColor::fromRgbF(
        a.redF() * (1.0 - t) + b.redF() * t,
        a.greenF() * (1.0 - t) + b.greenF() * t,
        a.blueF() * (1.0 - t) + b.blueF() * t,
        1.0
    );
}

} // namespace

Backend::Backend(QObject *parent) : QObject(parent) {
    loadTheme();
    setupThemeWatcher();

    // Daemon Unix socket setup
    m_reconnectTimer.setInterval(1500);
    m_reconnectTimer.setSingleShot(true);
    connect(&m_reconnectTimer, &QTimer::timeout, this, &Backend::connectDaemonSocket);

    connect(&m_socket, &QLocalSocket::connected, this, [this]() {
        m_daemonConnected = true;
        m_sockBuf.clear();
        m_socket.write(QStringLiteral("{\"cmd\":\"subscribe\",\"rate_hz\":%1,\"events_only\":false}\n")
                           .arg(m_telemetryHz).toUtf8());
        emit telemetryChanged();
    });
    connect(&m_socket, &QLocalSocket::disconnected, this, [this]() {
        m_daemonConnected = false;
        emit telemetryChanged();
        m_reconnectTimer.start();
    });
    connect(&m_socket, &QLocalSocket::errorOccurred, this, [this](QLocalSocket::LocalSocketError) {
        m_daemonConnected = false;
        emit telemetryChanged();
        if (!m_reconnectTimer.isActive()) {
            m_reconnectTimer.start();
        }
    });
    connect(&m_socket, &QLocalSocket::readyRead, this, [this]() {
        m_sockBuf.append(m_socket.readAll());
        int nl = -1;
        while ((nl = m_sockBuf.indexOf('\n')) >= 0) {
            const QByteArray line = m_sockBuf.left(nl).trimmed();
            m_sockBuf.remove(0, nl + 1);
            if (!line.isEmpty()) {
                handleSocketLine(line);
            }
        }
    });

    // Background async query processes
    connect(&m_glassesProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseGlassesJson(m_glassesProc.readAllStandardOutput());
                }
            });
    connect(&m_configProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseConfigJson(m_configProc.readAllStandardOutput());
                }
            });
    connect(&m_profilesProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseProfilesJson(m_profilesProc.readAllStandardOutput());
                }
            });
    connect(&m_displayProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                if (code == 0) {
                    parseDisplayJson(m_displayProc.readAllStandardOutput());
                }
            });

    // Serialized command queue process
    connect(&m_cmdProc, QOverload<int, QProcess::ExitStatus>::of(&QProcess::finished), this,
            [this](int code, QProcess::ExitStatus) {
                const QString stderrText = QString::fromUtf8(m_cmdProc.readAllStandardError()).trimmed();
                if (code == 0) {
                    if (!m_currentCmd.toastOnSuccess.isEmpty()) {
                        showToast(m_currentCmd.toastOnSuccess, false);
                    }
                } else {
                    const QString msg = stderrText.isEmpty()
                        ? QStringLiteral("Command failed (%1)").arg(m_currentCmd.program)
                        : stderrText.section('\n', 0, 0);
                    showToast(msg, true);
                }

                const QString kind = m_currentCmd.refreshKind;
                if (kind == QStringLiteral("all")) {
                    refreshAll();
                    // Ultrawide / 3D / profile switches re-plug DisplayPort for ~2 s, so the read
                    // above can still see the old mode: read the display and glasses again after.
                    QTimer::singleShot(2800, this, [this]() {
                        refreshGlasses();
                        refreshDisplay();
                    });
                } else if (kind == QStringLiteral("glasses")) {
                    refreshGlasses();
                } else if (kind == QStringLiteral("screen")) {
                    // The glasses animate size / distance for 500 ms, and in 2D a new distance
                    // also changes the size: read both once they have settled.
                    m_screenRefreshTimer.start();
                } else if (kind == QStringLiteral("config")) {
                    refreshConfig();
                } else if (kind == QStringLiteral("profiles")) {
                    refreshProfiles();
                } else if (kind == QStringLiteral("display")) {
                    refreshDisplay();
                }

                runNextCommand();
            });

    m_screenRefreshTimer.setSingleShot(true);
    m_screenRefreshTimer.setInterval(700);
    connect(&m_screenRefreshTimer, &QTimer::timeout, this, [this]() {
        refreshGlasses();
    });

    m_toastTimer.setSingleShot(true);
    m_toastTimer.setInterval(2600);
    connect(&m_toastTimer, &QTimer::timeout, this, [this]() {
        m_toastText.clear();
        m_toastIsError = false;
        emit uiChanged();
    });

    connectDaemonSocket();
    refreshAll();
}

Backend::~Backend() {
    auto stopProc = [](QProcess &p) {
        if (p.state() != QProcess::NotRunning) {
            p.terminate();
            if (!p.waitForFinished(300)) {
                p.kill();
                p.waitForFinished(200);
            }
        }
    };
    stopProc(m_glassesProc);
    stopProc(m_configProc);
    stopProc(m_profilesProc);
    stopProc(m_displayProc);
    stopProc(m_cmdProc);
}

void Backend::loadTheme() {
    QProcess proc;
    proc.start(QStringLiteral("omarchy"), {QStringLiteral("theme"), QStringLiteral("color"), QStringLiteral("--all")});
    if (!proc.waitForFinished(1200) || proc.exitCode() != 0) {
        return;
    }

    QHash<QString, QString> map;
    const QList<QByteArray> lines = proc.readAllStandardOutput().split('\n');
    for (const QByteArray &raw : lines) {
        const QList<QByteArray> parts = raw.trimmed().split('\t');
        if (parts.size() >= 2) {
            map.insert(QString::fromUtf8(parts[0]).trimmed(), QString::fromUtf8(parts[1]).trimmed());
        }
    }

    auto pick = [&](const QString &key, const QColor &fallback) -> QColor {
        const QString val = map.value(key);
        if (!val.isEmpty() && QColor::isValidColorName(val)) {
            return QColor(val);
        }
        return fallback;
    };

    m_darkMode = map.value(QStringLiteral("mode"), QStringLiteral("dark")) != QStringLiteral("light");
    m_bg = pick(QStringLiteral("background"), m_bg);
    m_bgDark = pick(QStringLiteral("dark_background"), blendColor(m_bg, QColor("#000000"), 0.2));
    m_fg = pick(QStringLiteral("foreground"), m_fg);
    m_fgMuted = pick(QStringLiteral("dark_foreground"), pick(QStringLiteral("muted"), m_fgMuted));
    m_accent = pick(QStringLiteral("accent"), m_accent);
    m_green = pick(QStringLiteral("green"), m_green);
    m_yellow = pick(QStringLiteral("yellow"), m_yellow);
    m_red = pick(QStringLiteral("red"), m_red);
    m_cyan = pick(QStringLiteral("cyan"), m_cyan);

    const QColor lighter = pick(QStringLiteral("lighter_background"), blendColor(m_bg, m_fg, 0.08));
    m_surface = m_darkMode ? blendColor(m_bg, lighter, 0.55) : blendColor(m_bg, m_fg, 0.04);
    m_surfaceAlt = lighter;
    m_border = pick(QStringLiteral("selection"), blendColor(m_bg, m_fg, 0.18));

    emit themeChanged();
}

void Backend::setupThemeWatcher() {
    const QString stateCurrent = QDir::homePath() + QStringLiteral("/.local/state/omarchy/current");
    if (QFileInfo::exists(stateCurrent)) {
        m_themeWatcher.addPath(stateCurrent);
    }
    connect(&m_themeWatcher, &QFileSystemWatcher::directoryChanged, this, [this]() {
        loadTheme();
    });
    connect(&m_themeWatcher, &QFileSystemWatcher::fileChanged, this, [this]() {
        loadTheme();
    });
}

void Backend::connectDaemonSocket() {
    if (m_socket.state() == QLocalSocket::ConnectedState ||
        m_socket.state() == QLocalSocket::ConnectingState) {
        return;
    }
    m_socket.connectToServer(defaultSocketPath());
}

void Backend::handleSocketLine(const QByteArray &line) {
    QJsonParseError err;
    const QJsonDocument doc = QJsonDocument::fromJson(line, &err);
    if (err.error != QJsonParseError::NoError || !doc.isObject()) {
        return;
    }
    const QJsonObject obj = doc.object();
    const QString type = obj.value(QStringLiteral("type")).toString();

    if (type == QStringLiteral("event")) {
        const QString evt = obj.value(QStringLiteral("event")).toString();
        if (evt == QStringLiteral("connected") || evt == QStringLiteral("disconnected")) {
            refreshAll();
        } else if (evt == QStringLiteral("config_reloaded")) {
            refreshConfig();
        }
        return;
    }

    if (type != QStringLiteral("state")) {
        return;
    }

    const bool prevConnected = m_connected;
    m_connected = obj.value(QStringLiteral("connected")).toBool(false);

    const QJsonObject dev = obj.value(QStringLiteral("device")).toObject();
    if (!dev.isEmpty()) {
        m_deviceProduct = dev.value(QStringLiteral("product")).toString(QStringLiteral("XREAL 1S"));
        m_deviceInterface = dev.value(QStringLiteral("interface")).toString();
        m_devicePeer = dev.value(QStringLiteral("peer")).toString();
        m_imuHz = dev.value(QStringLiteral("imu_hz")).toDouble(0.0);
    } else if (!m_connected) {
        m_imuHz = 0.0;
    }

    const QJsonObject worn = obj.value(QStringLiteral("worn")).toObject();
    m_wornState = worn.value(QStringLiteral("state")).toString(QStringLiteral("unknown"));
    m_wornSource = worn.value(QStringLiteral("source")).toString(QStringLiteral("none"));
    m_wornConfidence = worn.value(QStringLiteral("confidence")).toDouble(0.0);

    const QJsonObject motion = worn.value(QStringLiteral("motion")).toObject();
    if (!motion.isEmpty()) {
        m_gyroRms = motion.value(QStringLiteral("gyro_rms")).toDouble(0.0);
        m_rawGyroRms = motion.value(QStringLiteral("raw_gyro_rms")).toDouble(0.0);
        m_accelStd = motion.value(QStringLiteral("accel_std")).toDouble(0.0);
        m_angleExcursionDeg = motion.value(QStringLiteral("angle_excursion_deg")).toDouble(0.0);
        m_stillSecs = motion.value(QStringLiteral("still_secs")).toDouble(0.0);
        m_upsideDown = motion.value(QStringLiteral("upside_down")).toBool(false);
    } else if (!m_connected) {
        m_gyroRms = 0.0;
        m_rawGyroRms = 0.0;
        m_accelStd = 0.0;
        m_angleExcursionDeg = 0.0;
        m_stillSecs = 0.0;
        m_upsideDown = false;
    }

    const QJsonObject pose = obj.value(QStringLiteral("pose")).toObject();
    if (!pose.isEmpty()) {
        const QJsonObject e = pose.value(QStringLiteral("euler_deg")).toObject();
        const QJsonObject r = pose.value(QStringLiteral("relative_deg")).toObject();
        m_yaw = e.value(QStringLiteral("yaw")).toDouble(0.0);
        m_pitch = e.value(QStringLiteral("pitch")).toDouble(0.0);
        m_roll = e.value(QStringLiteral("roll")).toDouble(0.0);
        m_relYaw = r.value(QStringLiteral("yaw")).toDouble(0.0);
        m_relPitch = r.value(QStringLiteral("pitch")).toDouble(0.0);
        m_relRoll = r.value(QStringLiteral("roll")).toDouble(0.0);
        m_imuTempC = pose.value(QStringLiteral("temperature_c")).toDouble(0.0);
        m_calibrated = pose.value(QStringLiteral("calibrated")).toBool(false);
    }

    emit telemetryChanged();
    if (prevConnected != m_connected) {
        refreshGlasses();
        refreshDisplay();
    }
}

void Backend::refreshAll() {
    refreshGlasses();
    refreshConfig();
    refreshProfiles();
    refreshDisplay();
}

void Backend::refreshGlasses() {
    if (m_glassesProc.state() != QProcess::NotRunning) {
        return;
    }
    m_glassesProc.start(QStringLiteral("xreal-sense"), {QStringLiteral("glasses"), QStringLiteral("status")});
}

void Backend::refreshConfig() {
    if (m_configProc.state() != QProcess::NotRunning) {
        return;
    }
    m_configProc.start(QStringLiteral("xreal-sense"), {QStringLiteral("config"), QStringLiteral("get"), QStringLiteral("--json")});
}

void Backend::refreshProfiles() {
    if (m_profilesProc.state() != QProcess::NotRunning) {
        return;
    }
    m_profilesProc.start(QStringLiteral("xreal-sense"), {QStringLiteral("profile"), QStringLiteral("list"), QStringLiteral("--json")});
}

void Backend::refreshDisplay() {
    if (m_displayProc.state() != QProcess::NotRunning) {
        return;
    }
    m_displayProc.start(QStringLiteral("xreal"), {QStringLiteral("status")});
}

void Backend::parseGlassesJson(const QByteArray &data) {
    const QJsonDocument doc = QJsonDocument::fromJson(data);
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject o = doc.object();
    m_hwConnected = o.value(QStringLiteral("connected")).toBool(false);
    if (m_hwConnected) {
        m_productName = o.value(QStringLiteral("product_name")).toString(QStringLiteral("XREAL 1S"));
        m_swVersion = o.value(QStringLiteral("sw_version")).toString();
        m_systemVersion = o.value(QStringLiteral("system_version")).toString();
        m_hwVersion = o.value(QStringLiteral("hw_version")).toString();
        m_dspVersion = o.value(QStringLiteral("dsp_version")).toString();
        m_serialId = o.value(QStringLiteral("serial_id")).toString();

        m_brightness = o.value(QStringLiteral("brightness")).toInt(m_brightness);
        const int bLevels = o.value(QStringLiteral("brightness_levels")).toInt(10);
        m_brightnessMax = qMax(1, bLevels - 1);
        m_dimmer = o.value(QStringLiteral("dimmer")).toString(m_dimmer);
        m_dimmerRaw = o.value(QStringLiteral("dimmer_raw")).toInt(0);

        m_colorTemp = o.value(QStringLiteral("color_temp")).toInt(m_colorTemp);
        const int ctLevels = o.value(QStringLiteral("color_temp_levels")).toInt(9);
        m_colorTempMax = qMax(1, ctLevels - 1);

        m_ultrawide = o.value(QStringLiteral("ultrawide")).toBool(m_ultrawide);
        m_stabilizer = o.value(QStringLiteral("stabilizer")).toBool(m_stabilizer);
        m_mode3d = o.value(QStringLiteral("mode_3d")).toBool(m_mode3d);

        // Absent (null) on firmware that doesn't answer the size / distance commands.
        const QJsonValue sizePct = o.value(QStringLiteral("screen_size_pct"));
        const QJsonValue distanceM = o.value(QStringLiteral("screen_distance_m"));
        m_screenAdjustable = sizePct.isDouble() && distanceM.isDouble();
        if (m_screenAdjustable) {
            m_screenSizePct = sizePct.toInt();
            m_screenSizeMin = o.value(QStringLiteral("screen_size_min_pct")).toInt(80);
            m_screenSizeMax = o.value(QStringLiteral("screen_size_max_pct")).toInt(130);
            m_screenDistanceDm = qRound(distanceM.toDouble() * 10.0);
            m_screenDistanceMinDm = qRound(o.value(QStringLiteral("screen_distance_min_m")).toDouble(1.0) * 10.0);
            m_screenDistanceMaxDm = qRound(o.value(QStringLiteral("screen_distance_max_m")).toDouble(10.0) * 10.0);
            m_inchesPerSizePct = o.value(QStringLiteral("screen_diagonal_in")).toDouble(0.0) / qMax(1, m_screenSizePct);
        }
        m_autoShutdown = o.value(QStringLiteral("auto_shutdown")).toString(m_autoShutdown);
        m_proximitySleep = o.value(QStringLiteral("proximity_sleep")).toBool(m_proximitySleep);

        m_audioProtocol = o.value(QStringLiteral("audio_protocol")).toString(QStringLiteral("UAC"));
        m_ampVolumePct = o.value(QStringLiteral("amp_volume_pct")).toInt(100);
        m_chipTempC = o.value(QStringLiteral("chip_temp_c")).toDouble(0.0);
    }
    emit glassesChanged();
}

void Backend::parseConfigJson(const QByteArray &data) {
    const QJsonDocument doc = QJsonDocument::fromJson(data);
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject o = doc.object();
    const QJsonObject worn = o.value(QStringLiteral("worn")).toObject();
    m_wornEnabled = worn.value(QStringLiteral("enabled")).toBool(true);
    m_offDelaySecs = worn.value(QStringLiteral("off_delay_secs")).toDouble(5.0);
    m_stillGyroRms = worn.value(QStringLiteral("still_gyro_rms")).toDouble(0.0022);
    m_moveGyroRms = worn.value(QStringLiteral("move_gyro_rms")).toDouble(0.030);

    const QJsonObject actions = o.value(QStringLiteral("actions")).toObject();
    const QJsonObject takeOff = actions.value(QStringLiteral("on_take_off")).toObject();
    m_lockScreen = takeOff.value(QStringLiteral("lock_screen")).toBool(true);
    m_pauseMedia = takeOff.value(QStringLiteral("pause_media")).toBool(true);
    m_laptopScreenOn = takeOff.value(QStringLiteral("laptop_screen_on")).toBool(true);

    const QJsonObject putOn = actions.value(QStringLiteral("on_put_on")).toObject();
    m_laptopScreenOffIfAuto = putOn.value(QStringLiteral("laptop_screen_off_if_auto")).toBool(true);

    const QJsonObject idle = o.value(QStringLiteral("idle")).toObject();
    m_idleInhibit = idle.value(QStringLiteral("inhibit_while_worn")).toBool(true);

    const QJsonObject audio = o.value(QStringLiteral("audio")).toObject();
    m_audioFollowMe = audio.value(QStringLiteral("follow_me")).toBool(true);
    m_audioSwitchMic = audio.value(QStringLiteral("switch_mic")).toBool(false);

    const QJsonObject gc = o.value(QStringLiteral("glasses_control")).toObject();
    m_glassesControlEnabled = gc.value(QStringLiteral("enabled")).toBool(true);

    const QJsonObject px = o.value(QStringLiteral("parallax")).toObject();
    m_parallaxEnabled = px.value(QStringLiteral("enabled")).toBool(false);
    m_parallaxStyle = px.value(QStringLiteral("style")).toString(QStringLiteral("wallpaper"));
    m_parallaxTracking = px.value(QStringLiteral("tracking")).toString(QStringLiteral("spring"));
    m_parallaxStrength = px.value(QStringLiteral("strength")).toDouble(1.0);
    m_parallaxTileShadows = px.value(QStringLiteral("tile_shadows")).toBool(true);
    m_parallaxFloatingGlass = px.value(QStringLiteral("floating_glass")).toBool(false);
    m_parallaxInvert = px.value(QStringLiteral("invert")).toBool(false);
    m_parallaxAnimate = px.value(QStringLiteral("animate")).toBool(true);
    m_parallaxAnimationSpeed = px.value(QStringLiteral("animation_speed")).toDouble(0.5);

    emit configChanged();
}

void Backend::parseProfilesJson(const QByteArray &data) {
    const QJsonDocument doc = QJsonDocument::fromJson(data);
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject o = doc.object();
    m_activeProfile = o.value(QStringLiteral("active")).toString();

    QVariantList list;
    const QJsonObject map = o.value(QStringLiteral("profiles")).toObject();
    for (auto it = map.begin(); it != map.end(); ++it) {
        const QString id = it.key();
        const QJsonObject p = it.value().toObject();
        QVariantMap item;
        item.insert(QStringLiteral("id"), id);
        item.insert(QStringLiteral("name"), p.value(QStringLiteral("name")).toString(id));
        item.insert(QStringLiteral("description"), p.value(QStringLiteral("description")).toString());

        QStringList chips;
        if (p.contains(QStringLiteral("brightness"))) {
            chips << QStringLiteral("Brightness %1/9").arg(p.value(QStringLiteral("brightness")).toInt());
        }
        if (p.contains(QStringLiteral("dimmer"))) {
            QString d = p.value(QStringLiteral("dimmer")).toString();
            if (!d.isEmpty()) {
                d[0] = d[0].toUpper();
                chips << d;
            }
        }
        if (p.contains(QStringLiteral("color_temp"))) {
            const int ct = p.value(QStringLiteral("color_temp")).toInt(4);
            chips << (ct == 4 ? QStringLiteral("Std Color") : QStringLiteral("Color %1%2").arg(ct > 4 ? "+" : "").arg(ct - 4));
        }
        if (p.contains(QStringLiteral("screen_size_pct"))) {
            chips << QStringLiteral("Size %1%").arg(p.value(QStringLiteral("screen_size_pct")).toInt());
        }
        if (p.contains(QStringLiteral("screen_distance_m"))) {
            chips << QStringLiteral("%1 m").arg(p.value(QStringLiteral("screen_distance_m")).toDouble(), 0, 'f', 1);
        }
        if (p.contains(QStringLiteral("ultrawide"))) {
            chips << (p.value(QStringLiteral("ultrawide")).toBool() ? QStringLiteral("UltraWide 21:9") : QStringLiteral("16:10"));
        }
        if (p.contains(QStringLiteral("stabilizer"))) {
            chips << (p.value(QStringLiteral("stabilizer")).toBool() ? QStringLiteral("Stabilizer On") : QStringLiteral("Stabilizer Off"));
        }
        if (p.contains(QStringLiteral("scale"))) {
            chips << QStringLiteral("%1×").arg(p.value(QStringLiteral("scale")).toString());
        }
        if (p.contains(QStringLiteral("rate"))) {
            const QString r = p.value(QStringLiteral("rate")).toString();
            chips << (r == QStringLiteral("max") ? QStringLiteral("Auto Hz") : QStringLiteral("%1 Hz").arg(r));
        }
        if (p.contains(QStringLiteral("lock_screen"))) {
            chips << (p.value(QStringLiteral("lock_screen")).toBool() ? QStringLiteral("Auto-Lock") : QStringLiteral("No Auto-Lock"));
        }
        if (p.value(QStringLiteral("parallax_enabled")).toBool(false)) {
            const QString st = p.value(QStringLiteral("parallax_style")).toString(QStringLiteral("wallpaper"));
            chips << QStringLiteral("3D Parallax (%1)").arg(st);
        }
        if (p.contains(QStringLiteral("omarchy_theme"))) {
            const QString th = p.value(QStringLiteral("omarchy_theme")).toString();
            if (!th.isEmpty()) {
                chips << QStringLiteral("Theme: %1").arg(th);
            }
        }

        item.insert(QStringLiteral("chips"), chips);
        list.append(item);
    }

    m_profiles = list;
    emit profilesChanged();
}

void Backend::parseDisplayJson(const QByteArray &data) {
    const QJsonDocument doc = QJsonDocument::fromJson(data);
    if (!doc.isObject()) {
        return;
    }
    const QJsonObject o = doc.object();
    m_displayConnected = o.value(QStringLiteral("connected")).toBool(false);
    m_displayAspect = o.value(QStringLiteral("aspect")).toString();
    m_displayWidth = o.value(QStringLiteral("width")).toInt(0);
    m_displayHeight = o.value(QStringLiteral("height")).toInt(0);
    m_displayRefresh = o.value(QStringLiteral("refresh")).toInt(0);
    m_displayScale = o.value(QStringLiteral("scale")).toDouble(1.25);
    m_displayLogical = o.value(QStringLiteral("logical")).toString();
    m_displayLaptop = o.value(QStringLiteral("laptop")).toString() == QStringLiteral("on");
    m_displayMirror = o.value(QStringLiteral("mirror")).toString() == QStringLiteral("on");
    m_displayAuto = o.value(QStringLiteral("auto")).toString(QStringLiteral("on")) == QStringLiteral("on");
    m_displayRatePref = o.value(QStringLiteral("ratePref")).toString(QStringLiteral("max"));

    QVariantList rates;
    const QJsonArray arr = o.value(QStringLiteral("rates")).toArray();
    for (const QJsonValue &v : arr) {
        rates.append(v.toInt());
    }
    m_displayRates = rates;
    emit displayChanged();
}

QString Backend::activeProfileName() const {
    for (const QVariant &v : m_profiles) {
        const QVariantMap m = v.toMap();
        if (m.value(QStringLiteral("id")).toString() == m_activeProfile) {
            return m.value(QStringLiteral("name")).toString();
        }
    }
    return m_activeProfile;
}

void Backend::setGlasses(const QString &setting, const QString &value) {
    // Optimistic state updates so sliders and toggles feel instant
    if (setting == QStringLiteral("brightness")) {
        m_brightness = value.toInt();
    } else if (setting == QStringLiteral("dimmer")) {
        m_dimmer = value;
    } else if (setting == QStringLiteral("color-temp")) {
        m_colorTemp = value.toInt();
    } else if (setting == QStringLiteral("ultrawide")) {
        m_ultrawide = (value == QStringLiteral("on") || value == QStringLiteral("true"));
    } else if (setting == QStringLiteral("stabilizer")) {
        m_stabilizer = (value == QStringLiteral("on") || value == QStringLiteral("true"));
    } else if (setting == QStringLiteral("mode-3d")) {
        m_mode3d = (value == QStringLiteral("on") || value == QStringLiteral("true") || value == QStringLiteral("3d"));
    } else if (setting == QStringLiteral("size")) {
        m_screenSizePct = value.toInt();
    } else if (setting == QStringLiteral("distance")) {
        m_screenDistanceDm = qRound(value.toDouble() * 10.0);
        m_inchesPerSizePct = 0.0; // depends on distance; the next read fills it in again
    } else if (setting == QStringLiteral("auto-shutdown")) {
        m_autoShutdown = value;
    } else if (setting == QStringLiteral("proximity-sleep")) {
        m_proximitySleep = (value == QStringLiteral("on") || value == QStringLiteral("true"));
    }
    emit glassesChanged();

    QString refresh = QStringLiteral("glasses");
    if (setting == QStringLiteral("ultrawide") || setting == QStringLiteral("mode-3d")) {
        refresh = QStringLiteral("all");
    } else if (setting == QStringLiteral("size") || setting == QStringLiteral("distance")) {
        refresh = QStringLiteral("screen");
    }

    enqueueCommand({
        QStringLiteral("xreal-sense"),
        {QStringLiteral("glasses"), QStringLiteral("set"), setting, value},
        QString(),
        refresh,
    });
}

void Backend::recenter() {
    if (m_hwConnected && m_glassesControlEnabled) {
        enqueueCommand({
            QStringLiteral("xreal-sense"),
            {QStringLiteral("glasses"), QStringLiteral("recenter")},
            QStringLiteral("Recentered X1 spatial screen and pose"),
            QString(),
        });
    } else {
        enqueueCommand({
            QStringLiteral("xreal-sense"),
            {QStringLiteral("recenter")},
            QStringLiteral("Recentered host pose"),
            QString(),
        });
    }
}

void Backend::recalibrate() {
    enqueueCommand({
        QStringLiteral("xreal-sense"),
        {QStringLiteral("recalibrate")},
        QStringLiteral("Restarted gyro bias calibration"),
        QString(),
    });
}

void Backend::setConfig(const QString &key, const QString &value) {
    const bool b = (value == QStringLiteral("true") || value == QStringLiteral("on") || value == QStringLiteral("1"));
    if (key == QStringLiteral("worn.enabled")) m_wornEnabled = b;
    else if (key == QStringLiteral("worn.off_delay_secs")) m_offDelaySecs = value.toDouble();
    else if (key == QStringLiteral("actions.on_take_off.lock_screen")) m_lockScreen = b;
    else if (key == QStringLiteral("actions.on_take_off.pause_media")) m_pauseMedia = b;
    else if (key == QStringLiteral("actions.on_take_off.laptop_screen_on")) m_laptopScreenOn = b;
    else if (key == QStringLiteral("actions.on_put_on.laptop_screen_off_if_auto")) m_laptopScreenOffIfAuto = b;
    else if (key == QStringLiteral("idle.inhibit_while_worn")) m_idleInhibit = b;
    else if (key == QStringLiteral("audio.follow_me")) m_audioFollowMe = b;
    else if (key == QStringLiteral("audio.switch_mic")) m_audioSwitchMic = b;
    else if (key == QStringLiteral("glasses_control.enabled")) m_glassesControlEnabled = b;
    else if (key == QStringLiteral("parallax.enabled")) m_parallaxEnabled = b;
    else if (key == QStringLiteral("parallax.style")) m_parallaxStyle = value;
    else if (key == QStringLiteral("parallax.tracking")) m_parallaxTracking = value;
    else if (key == QStringLiteral("parallax.strength")) m_parallaxStrength = value.toDouble();
    else if (key == QStringLiteral("parallax.tile_shadows")) m_parallaxTileShadows = b;
    else if (key == QStringLiteral("parallax.floating_glass")) m_parallaxFloatingGlass = b;
    else if (key == QStringLiteral("parallax.invert")) m_parallaxInvert = b;
    else if (key == QStringLiteral("parallax.animate")) m_parallaxAnimate = b;
    else if (key == QStringLiteral("parallax.animation_speed")) m_parallaxAnimationSpeed = value.toDouble();
    emit configChanged();

    enqueueCommand({
        QStringLiteral("xreal-sense"),
        {QStringLiteral("config"), QStringLiteral("set"), key, value},
        QString(),
        QStringLiteral("config"),
    });
}

void Backend::setDisplay(const QStringList &args) {
    if (args.size() >= 2) {
        if (args[0] == QStringLiteral("laptop") && args[1] == QStringLiteral("toggle")) m_displayLaptop = !m_displayLaptop;
        else if (args[0] == QStringLiteral("mirror") && args[1] == QStringLiteral("toggle")) m_displayMirror = !m_displayMirror;
        else if (args[0] == QStringLiteral("auto") && args[1] == QStringLiteral("toggle")) m_displayAuto = !m_displayAuto;
        else if (args[0] == QStringLiteral("scale")) m_displayScale = args[1].toDouble();
        else if (args[0] == QStringLiteral("rate")) m_displayRatePref = args[1];
        emit displayChanged();
    }
    enqueueCommand({
        QStringLiteral("xreal"),
        args,
        QString(),
        QStringLiteral("display"),
    });
}

void Backend::applyProfile(const QString &id) {
    m_activeProfile = id;
    emit profilesChanged();
    enqueueCommand({
        QStringLiteral("xreal-sense"),
        {QStringLiteral("profile"), QStringLiteral("apply"), id},
        QStringLiteral("Applied profile '%1'").arg(activeProfileName()),
        QStringLiteral("all"),
    });
}

void Backend::saveProfile(const QString &name, const QString &description, const QString &id) {
    const QString trimmed = name.trimmed();
    if (trimmed.isEmpty()) {
        showToast(QStringLiteral("Enter a profile name first"), true);
        return;
    }
    QStringList args{QStringLiteral("profile"), QStringLiteral("save"), trimmed};
    if (!description.trimmed().isEmpty()) {
        args << QStringLiteral("--description") << description.trimmed();
    }
    if (!id.trimmed().isEmpty()) {
        args << QStringLiteral("--id") << id.trimmed();
    }
    enqueueCommand({
        QStringLiteral("xreal-sense"),
        args,
        QStringLiteral("Saved profile '%1'").arg(trimmed),
        QStringLiteral("profiles"),
    });
}

void Backend::deleteProfile(const QString &id) {
    enqueueCommand({
        QStringLiteral("xreal-sense"),
        {QStringLiteral("profile"), QStringLiteral("delete"), id},
        QStringLiteral("Deleted profile"),
        QStringLiteral("profiles"),
    });
}

void Backend::enqueueCommand(QueuedCommand cmd) {
    m_cmdQueue.enqueue(std::move(cmd));
    if (m_cmdProc.state() == QProcess::NotRunning) {
        runNextCommand();
    }
}

void Backend::runNextCommand() {
    if (m_cmdQueue.isEmpty()) {
        if (m_busy) {
            m_busy = false;
            emit uiChanged();
        }
        return;
    }
    m_currentCmd = m_cmdQueue.dequeue();
    if (!m_busy) {
        m_busy = true;
        emit uiChanged();
    }
    m_cmdProc.start(m_currentCmd.program, m_currentCmd.args);
}

void Backend::showToast(const QString &text, bool isError) {
    m_toastText = text;
    m_toastIsError = isError;
    emit uiChanged();
    m_toastTimer.start();
}

void Backend::setTelemetryRate(int hz) {
    hz = qBound(1, hz, 60);
    if (hz == m_telemetryHz) {
        return;
    }
    m_telemetryHz = hz;
    if (m_socket.state() == QLocalSocket::ConnectedState) {
        m_socket.write(QStringLiteral("{\"cmd\":\"subscribe\",\"rate_hz\":%1,\"events_only\":false}\n")
                           .arg(m_telemetryHz).toUtf8());
    }
}
