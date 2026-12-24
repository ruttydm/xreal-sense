#pragma once

#include <QColor>
#include <QFileSystemWatcher>
#include <QJsonObject>
#include <QLocalSocket>
#include <QObject>
#include <QProcess>
#include <QQueue>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

struct QueuedCommand {
    QString program;
    QStringList args;
    QString toastOnSuccess;
    QString refreshKind; // "glasses", "config", "profiles", "display", "all"
};

class Backend : public QObject {
    Q_OBJECT

    // ---- Omarchy live theme palette ----
    Q_PROPERTY(QColor bg READ bg NOTIFY themeChanged)
    Q_PROPERTY(QColor bgDark READ bgDark NOTIFY themeChanged)
    Q_PROPERTY(QColor surface READ surface NOTIFY themeChanged)
    Q_PROPERTY(QColor surfaceAlt READ surfaceAlt NOTIFY themeChanged)
    Q_PROPERTY(QColor border READ border NOTIFY themeChanged)
    Q_PROPERTY(QColor fg READ fg NOTIFY themeChanged)
    Q_PROPERTY(QColor fgMuted READ fgMuted NOTIFY themeChanged)
    Q_PROPERTY(QColor accent READ accent NOTIFY themeChanged)
    Q_PROPERTY(QColor green READ green NOTIFY themeChanged)
    Q_PROPERTY(QColor yellow READ yellow NOTIFY themeChanged)
    Q_PROPERTY(QColor red READ red NOTIFY themeChanged)
    Q_PROPERTY(QColor cyan READ cyan NOTIFY themeChanged)
    Q_PROPERTY(bool darkMode READ darkMode NOTIFY themeChanged)

    // ---- Live daemon Unix socket telemetry ----
    Q_PROPERTY(bool daemonConnected READ daemonConnected NOTIFY telemetryChanged)
    Q_PROPERTY(bool connected READ connected NOTIFY telemetryChanged)
    Q_PROPERTY(QString wornState READ wornState NOTIFY telemetryChanged)
    Q_PROPERTY(QString wornSource READ wornSource NOTIFY telemetryChanged)
    Q_PROPERTY(double wornConfidence READ wornConfidence NOTIFY telemetryChanged)
    Q_PROPERTY(QString deviceProduct READ deviceProduct NOTIFY telemetryChanged)
    Q_PROPERTY(QString deviceInterface READ deviceInterface NOTIFY telemetryChanged)
    Q_PROPERTY(QString devicePeer READ devicePeer NOTIFY telemetryChanged)
    Q_PROPERTY(double imuHz READ imuHz NOTIFY telemetryChanged)
    Q_PROPERTY(double yaw READ yaw NOTIFY telemetryChanged)
    Q_PROPERTY(double pitch READ pitch NOTIFY telemetryChanged)
    Q_PROPERTY(double roll READ roll NOTIFY telemetryChanged)
    Q_PROPERTY(double relYaw READ relYaw NOTIFY telemetryChanged)
    Q_PROPERTY(double relPitch READ relPitch NOTIFY telemetryChanged)
    Q_PROPERTY(double relRoll READ relRoll NOTIFY telemetryChanged)
    Q_PROPERTY(double imuTempC READ imuTempC NOTIFY telemetryChanged)
    Q_PROPERTY(bool calibrated READ calibrated NOTIFY telemetryChanged)
    Q_PROPERTY(double gyroRms READ gyroRms NOTIFY telemetryChanged)
    Q_PROPERTY(double rawGyroRms READ rawGyroRms NOTIFY telemetryChanged)
    Q_PROPERTY(double accelStd READ accelStd NOTIFY telemetryChanged)
    Q_PROPERTY(double angleExcursionDeg READ angleExcursionDeg NOTIFY telemetryChanged)
    Q_PROPERTY(double stillSecs READ stillSecs NOTIFY telemetryChanged)
    Q_PROPERTY(bool upsideDown READ upsideDown NOTIFY telemetryChanged)

    // ---- Port 52999 hardware state ----
    Q_PROPERTY(bool hwConnected READ hwConnected NOTIFY glassesChanged)
    Q_PROPERTY(QString productName READ productName NOTIFY glassesChanged)
    Q_PROPERTY(QString swVersion READ swVersion NOTIFY glassesChanged)
    Q_PROPERTY(QString systemVersion READ systemVersion NOTIFY glassesChanged)
    Q_PROPERTY(QString hwVersion READ hwVersion NOTIFY glassesChanged)
    Q_PROPERTY(QString dspVersion READ dspVersion NOTIFY glassesChanged)
    Q_PROPERTY(QString serialId READ serialId NOTIFY glassesChanged)
    Q_PROPERTY(int brightness READ brightness NOTIFY glassesChanged)
    Q_PROPERTY(int brightnessMax READ brightnessMax NOTIFY glassesChanged)
    Q_PROPERTY(QString dimmer READ dimmer NOTIFY glassesChanged)
    Q_PROPERTY(int dimmerRaw READ dimmerRaw NOTIFY glassesChanged)
    Q_PROPERTY(int colorTemp READ colorTemp NOTIFY glassesChanged)
    Q_PROPERTY(int colorTempMax READ colorTempMax NOTIFY glassesChanged)
    Q_PROPERTY(bool ultrawide READ ultrawide NOTIFY glassesChanged)
    Q_PROPERTY(bool stabilizer READ stabilizer NOTIFY glassesChanged)
    Q_PROPERTY(bool mode3d READ mode3d NOTIFY glassesChanged)
    // Spatial screen: size in percent, distance in decimetres (whole slider steps).
    Q_PROPERTY(bool screenAdjustable READ screenAdjustable NOTIFY glassesChanged)
    Q_PROPERTY(int screenSizePct READ screenSizePct NOTIFY glassesChanged)
    Q_PROPERTY(int screenSizeMin READ screenSizeMin NOTIFY glassesChanged)
    Q_PROPERTY(int screenSizeMax READ screenSizeMax NOTIFY glassesChanged)
    Q_PROPERTY(int screenDistanceDm READ screenDistanceDm NOTIFY glassesChanged)
    Q_PROPERTY(int screenDistanceMinDm READ screenDistanceMinDm NOTIFY glassesChanged)
    Q_PROPERTY(int screenDistanceMaxDm READ screenDistanceMaxDm NOTIFY glassesChanged)
    Q_PROPERTY(double inchesPerSizePct READ inchesPerSizePct NOTIFY glassesChanged)
    Q_PROPERTY(QString autoShutdown READ autoShutdown NOTIFY glassesChanged)
    Q_PROPERTY(bool proximitySleep READ proximitySleep NOTIFY glassesChanged)
    Q_PROPERTY(QString audioProtocol READ audioProtocol NOTIFY glassesChanged)
    Q_PROPERTY(int ampVolumePct READ ampVolumePct NOTIFY glassesChanged)
    Q_PROPERTY(double chipTempC READ chipTempC NOTIFY glassesChanged)

    // ---- Host display state (`xreal status`) ----
    Q_PROPERTY(bool displayConnected READ displayConnected NOTIFY displayChanged)
    Q_PROPERTY(QString displayAspect READ displayAspect NOTIFY displayChanged)
    Q_PROPERTY(int displayWidth READ displayWidth NOTIFY displayChanged)
    Q_PROPERTY(int displayHeight READ displayHeight NOTIFY displayChanged)
    Q_PROPERTY(int displayRefresh READ displayRefresh NOTIFY displayChanged)
    Q_PROPERTY(double displayScale READ displayScale NOTIFY displayChanged)
    Q_PROPERTY(QString displayLogical READ displayLogical NOTIFY displayChanged)
    Q_PROPERTY(bool displayLaptop READ displayLaptop NOTIFY displayChanged)
    Q_PROPERTY(bool displayMirror READ displayMirror NOTIFY displayChanged)
    Q_PROPERTY(bool displayAuto READ displayAuto NOTIFY displayChanged)
    Q_PROPERTY(QString displayRatePref READ displayRatePref NOTIFY displayChanged)
    Q_PROPERTY(QVariantList displayRates READ displayRates NOTIFY displayChanged)

    // ---- xreal-sense config ----
    Q_PROPERTY(bool wornEnabled READ wornEnabled NOTIFY configChanged)
    Q_PROPERTY(double offDelaySecs READ offDelaySecs NOTIFY configChanged)
    Q_PROPERTY(double stillGyroRms READ stillGyroRms NOTIFY configChanged)
    Q_PROPERTY(double moveGyroRms READ moveGyroRms NOTIFY configChanged)
    Q_PROPERTY(bool lockScreen READ lockScreen NOTIFY configChanged)
    Q_PROPERTY(bool pauseMedia READ pauseMedia NOTIFY configChanged)
    Q_PROPERTY(bool laptopScreenOn READ laptopScreenOn NOTIFY configChanged)
    Q_PROPERTY(bool laptopScreenOffIfAuto READ laptopScreenOffIfAuto NOTIFY configChanged)
    Q_PROPERTY(bool idleInhibit READ idleInhibit NOTIFY configChanged)
    Q_PROPERTY(bool audioFollowMe READ audioFollowMe NOTIFY configChanged)
    Q_PROPERTY(bool audioSwitchMic READ audioSwitchMic NOTIFY configChanged)
    Q_PROPERTY(bool glassesControlEnabled READ glassesControlEnabled NOTIFY configChanged)
    Q_PROPERTY(bool parallaxEnabled READ parallaxEnabled NOTIFY configChanged)
    Q_PROPERTY(QString parallaxStyle READ parallaxStyle NOTIFY configChanged)
    Q_PROPERTY(QString parallaxTracking READ parallaxTracking NOTIFY configChanged)
    Q_PROPERTY(double parallaxStrength READ parallaxStrength NOTIFY configChanged)
    Q_PROPERTY(bool parallaxTileShadows READ parallaxTileShadows NOTIFY configChanged)
    Q_PROPERTY(bool parallaxFloatingGlass READ parallaxFloatingGlass NOTIFY configChanged)
    Q_PROPERTY(bool parallaxInvert READ parallaxInvert NOTIFY configChanged)
    Q_PROPERTY(bool parallaxAnimate READ parallaxAnimate NOTIFY configChanged)
    Q_PROPERTY(double parallaxAnimationSpeed READ parallaxAnimationSpeed NOTIFY configChanged)

    // ---- Profiles ----
    Q_PROPERTY(QVariantList profiles READ profiles NOTIFY profilesChanged)
    Q_PROPERTY(QString activeProfile READ activeProfile NOTIFY profilesChanged)
    Q_PROPERTY(QString activeProfileName READ activeProfileName NOTIFY profilesChanged)

    // ---- UI feedback ----
    Q_PROPERTY(bool busy READ busy NOTIFY uiChanged)
    Q_PROPERTY(QString toastText READ toastText NOTIFY uiChanged)
    Q_PROPERTY(bool toastIsError READ toastIsError NOTIFY uiChanged)

public:
    explicit Backend(QObject *parent = nullptr);
    ~Backend() override;

    // Theme getters
    QColor bg() const { return m_bg; }
    QColor bgDark() const { return m_bgDark; }
    QColor surface() const { return m_surface; }
    QColor surfaceAlt() const { return m_surfaceAlt; }
    QColor border() const { return m_border; }
    QColor fg() const { return m_fg; }
    QColor fgMuted() const { return m_fgMuted; }
    QColor accent() const { return m_accent; }
    QColor green() const { return m_green; }
    QColor yellow() const { return m_yellow; }
    QColor red() const { return m_red; }
    QColor cyan() const { return m_cyan; }
    bool darkMode() const { return m_darkMode; }

    // Telemetry getters
    bool daemonConnected() const { return m_daemonConnected; }
    bool connected() const { return m_connected; }
    QString wornState() const { return m_wornState; }
    QString wornSource() const { return m_wornSource; }
    double wornConfidence() const { return m_wornConfidence; }
    QString deviceProduct() const { return m_deviceProduct; }
    QString deviceInterface() const { return m_deviceInterface; }
    QString devicePeer() const { return m_devicePeer; }
    double imuHz() const { return m_imuHz; }
    double yaw() const { return m_yaw; }
    double pitch() const { return m_pitch; }
    double roll() const { return m_roll; }
    double relYaw() const { return m_relYaw; }
    double relPitch() const { return m_relPitch; }
    double relRoll() const { return m_relRoll; }
    double imuTempC() const { return m_imuTempC; }
    bool calibrated() const { return m_calibrated; }
    double gyroRms() const { return m_gyroRms; }
    double rawGyroRms() const { return m_rawGyroRms; }
    double accelStd() const { return m_accelStd; }
    double angleExcursionDeg() const { return m_angleExcursionDeg; }
    double stillSecs() const { return m_stillSecs; }
    bool upsideDown() const { return m_upsideDown; }

    // Hardware getters
    bool hwConnected() const { return m_hwConnected; }
    QString productName() const { return m_productName; }
    QString swVersion() const { return m_swVersion; }
    QString systemVersion() const { return m_systemVersion; }
    QString hwVersion() const { return m_hwVersion; }
    QString dspVersion() const { return m_dspVersion; }
    QString serialId() const { return m_serialId; }
    int brightness() const { return m_brightness; }
    int brightnessMax() const { return m_brightnessMax; }
    QString dimmer() const { return m_dimmer; }
    int dimmerRaw() const { return m_dimmerRaw; }
    int colorTemp() const { return m_colorTemp; }
    int colorTempMax() const { return m_colorTempMax; }
    bool ultrawide() const { return m_ultrawide; }
    bool stabilizer() const { return m_stabilizer; }
    bool mode3d() const { return m_mode3d; }
    bool screenAdjustable() const { return m_screenAdjustable; }
    int screenSizePct() const { return m_screenSizePct; }
    int screenSizeMin() const { return m_screenSizeMin; }
    int screenSizeMax() const { return m_screenSizeMax; }
    int screenDistanceDm() const { return m_screenDistanceDm; }
    int screenDistanceMinDm() const { return m_screenDistanceMinDm; }
    int screenDistanceMaxDm() const { return m_screenDistanceMaxDm; }
    double inchesPerSizePct() const { return m_inchesPerSizePct; }
    QString autoShutdown() const { return m_autoShutdown; }
    bool proximitySleep() const { return m_proximitySleep; }
    QString audioProtocol() const { return m_audioProtocol; }
    int ampVolumePct() const { return m_ampVolumePct; }
    double chipTempC() const { return m_chipTempC; }

    // Display getters
    bool displayConnected() const { return m_displayConnected; }
    QString displayAspect() const { return m_displayAspect; }
    int displayWidth() const { return m_displayWidth; }
    int displayHeight() const { return m_displayHeight; }
    int displayRefresh() const { return m_displayRefresh; }
    double displayScale() const { return m_displayScale; }
    QString displayLogical() const { return m_displayLogical; }
    bool displayLaptop() const { return m_displayLaptop; }
    bool displayMirror() const { return m_displayMirror; }
    bool displayAuto() const { return m_displayAuto; }
    QString displayRatePref() const { return m_displayRatePref; }
    QVariantList displayRates() const { return m_displayRates; }

    // Config getters
    bool wornEnabled() const { return m_wornEnabled; }
    double offDelaySecs() const { return m_offDelaySecs; }
    double stillGyroRms() const { return m_stillGyroRms; }
    double moveGyroRms() const { return m_moveGyroRms; }
    bool lockScreen() const { return m_lockScreen; }
    bool pauseMedia() const { return m_pauseMedia; }
    bool laptopScreenOn() const { return m_laptopScreenOn; }
    bool laptopScreenOffIfAuto() const { return m_laptopScreenOffIfAuto; }
    bool idleInhibit() const { return m_idleInhibit; }
    bool audioFollowMe() const { return m_audioFollowMe; }
    bool audioSwitchMic() const { return m_audioSwitchMic; }
    bool glassesControlEnabled() const { return m_glassesControlEnabled; }
    bool parallaxEnabled() const { return m_parallaxEnabled; }
    QString parallaxStyle() const { return m_parallaxStyle; }
    QString parallaxTracking() const { return m_parallaxTracking; }
    double parallaxStrength() const { return m_parallaxStrength; }
    bool parallaxTileShadows() const { return m_parallaxTileShadows; }
    bool parallaxFloatingGlass() const { return m_parallaxFloatingGlass; }
    bool parallaxInvert() const { return m_parallaxInvert; }
    bool parallaxAnimate() const { return m_parallaxAnimate; }
    double parallaxAnimationSpeed() const { return m_parallaxAnimationSpeed; }

    // Profiles getters
    QVariantList profiles() const { return m_profiles; }
    QString activeProfile() const { return m_activeProfile; }
    QString activeProfileName() const;

    // UI feedback
    bool busy() const { return m_busy; }
    QString toastText() const { return m_toastText; }
    bool toastIsError() const { return m_toastIsError; }

    Q_INVOKABLE void refreshAll();
    Q_INVOKABLE void refreshGlasses();
    Q_INVOKABLE void refreshConfig();
    Q_INVOKABLE void refreshProfiles();
    Q_INVOKABLE void refreshDisplay();

    Q_INVOKABLE void setGlasses(const QString &setting, const QString &value);
    Q_INVOKABLE void recenter();
    Q_INVOKABLE void recalibrate();
    // Telemetry stream rate: 15 Hz only while something live (Telemetry tab) is on screen.
    Q_INVOKABLE void setTelemetryRate(int hz);
    Q_INVOKABLE void setConfig(const QString &key, const QString &value);
    Q_INVOKABLE void setDisplay(const QStringList &args);

    Q_INVOKABLE void applyProfile(const QString &id);
    Q_INVOKABLE void saveProfile(const QString &name, const QString &description, const QString &id = QString());
    Q_INVOKABLE void deleteProfile(const QString &id);

signals:
    void themeChanged();
    void telemetryChanged();
    void glassesChanged();
    void displayChanged();
    void configChanged();
    void profilesChanged();
    void uiChanged();

private:
    void loadTheme();
    void setupThemeWatcher();
    void connectDaemonSocket();
    void handleSocketLine(const QByteArray &line);
    void enqueueCommand(QueuedCommand cmd);
    void runNextCommand();
    void showToast(const QString &text, bool isError = false);

    void parseGlassesJson(const QByteArray &data);
    void parseConfigJson(const QByteArray &data);
    void parseProfilesJson(const QByteArray &data);
    void parseDisplayJson(const QByteArray &data);

    // Theme colors (Gruvbox Dark Material defaults, overwritten live by omarchy theme)
    QColor m_bg{"#282828"};
    QColor m_bgDark{"#1e1e1e"};
    QColor m_surface{"#32302f"};
    QColor m_surfaceAlt{"#3c3836"};
    QColor m_border{"#504945"};
    QColor m_fg{"#d4be98"};
    QColor m_fgMuted{"#928374"};
    QColor m_accent{"#7daea3"};
    QColor m_green{"#a9b665"};
    QColor m_yellow{"#d8a657"};
    QColor m_red{"#ea6962"};
    QColor m_cyan{"#89b482"};
    bool m_darkMode = true;
    QFileSystemWatcher m_themeWatcher;

    // Socket
    QLocalSocket m_socket;
    QByteArray m_sockBuf;
    QTimer m_reconnectTimer;
    bool m_daemonConnected = false;
    bool m_connected = false;
    QString m_wornState{"unknown"};
    QString m_wornSource{"none"};
    double m_wornConfidence = 0.0;
    QString m_deviceProduct{"XREAL 1S"};
    QString m_deviceInterface;
    QString m_devicePeer;
    double m_imuHz = 0.0;
    double m_yaw = 0.0;
    double m_pitch = 0.0;
    double m_roll = 0.0;
    double m_relYaw = 0.0;
    double m_relPitch = 0.0;
    double m_relRoll = 0.0;
    double m_imuTempC = 0.0;
    bool m_calibrated = false;
    int m_telemetryHz = 2;
    double m_gyroRms = 0.0;
    double m_rawGyroRms = 0.0;
    double m_accelStd = 0.0;
    double m_angleExcursionDeg = 0.0;
    double m_stillSecs = 0.0;
    bool m_upsideDown = false;

    // Hardware
    bool m_hwConnected = false;
    QString m_productName{"XREAL 1S"};
    QString m_swVersion;
    QString m_systemVersion;
    QString m_hwVersion;
    QString m_dspVersion;
    QString m_serialId;
    int m_brightness = 9;
    int m_brightnessMax = 9;
    QString m_dimmer{"theater"};
    int m_dimmerRaw = 0;
    int m_colorTemp = 4;
    int m_colorTempMax = 8;
    bool m_ultrawide = false;
    bool m_stabilizer = true;
    bool m_mode3d = false;
    bool m_screenAdjustable = true;
    int m_screenSizePct = 100;
    int m_screenSizeMin = 80;
    int m_screenSizeMax = 130;
    int m_screenDistanceDm = 40;
    int m_screenDistanceMinDm = 10;
    int m_screenDistanceMaxDm = 100;
    double m_inchesPerSizePct = 0.0; // 0 = diagonal unknown
    QString m_autoShutdown{"10m"};
    bool m_proximitySleep = true;
    QString m_audioProtocol{"UAC"};
    int m_ampVolumePct = 100;
    double m_chipTempC = 0.0;

    // Display
    bool m_displayConnected = false;
    QString m_displayAspect;
    int m_displayWidth = 0;
    int m_displayHeight = 0;
    int m_displayRefresh = 0;
    double m_displayScale = 1.25;
    QString m_displayLogical;
    bool m_displayLaptop = false;
    bool m_displayMirror = false;
    bool m_displayAuto = true;
    QString m_displayRatePref{"max"};
    QVariantList m_displayRates;

    // Config
    bool m_wornEnabled = true;
    double m_offDelaySecs = 5.0;
    double m_stillGyroRms = 0.0022;
    double m_moveGyroRms = 0.030;
    bool m_lockScreen = true;
    bool m_pauseMedia = true;
    bool m_laptopScreenOn = true;
    bool m_laptopScreenOffIfAuto = true;
    bool m_idleInhibit = true;
    bool m_audioFollowMe = true;
    bool m_audioSwitchMic = false;
    bool m_glassesControlEnabled = true;
    bool m_parallaxEnabled = false;
    QString m_parallaxStyle{"wallpaper"};
    QString m_parallaxTracking{"spring"};
    double m_parallaxStrength = 1.0;
    bool m_parallaxTileShadows = true;
    bool m_parallaxFloatingGlass = false;
    bool m_parallaxInvert = false;
    bool m_parallaxAnimate = true;
    double m_parallaxAnimationSpeed = 0.5;

    // Profiles
    QVariantList m_profiles;
    QString m_activeProfile;

    // Processes
    QProcess m_glassesProc;
    QProcess m_configProc;
    QProcess m_profilesProc;
    QProcess m_displayProc;
    QProcess m_cmdProc;
    QQueue<QueuedCommand> m_cmdQueue;
    QueuedCommand m_currentCmd;
    bool m_busy = false;
    QString m_toastText;
    bool m_toastIsError = false;
    QTimer m_toastTimer;
    QTimer m_screenRefreshTimer;
};
