#pragma once

#include <QColor>
#include <QElapsedTimer>
#include <QFileSystemWatcher>
#include <QLocalSocket>
#include <QObject>
#include <QProcess>
#include <QScreen>
#include <QString>
#include <QTimer>
#include <QUrl>
#include <QVariantList>

class ParallaxBackend : public QObject {
    Q_OBJECT

    // ---- Parallax state (smoothly normalized -1..+1) ----
    Q_PROPERTY(double offsetX READ offsetX NOTIFY poseChanged)
    Q_PROPERTY(double offsetY READ offsetY NOTIFY poseChanged)
    Q_PROPERTY(double rollDeg READ rollDeg NOTIFY poseChanged)
    Q_PROPERTY(bool active READ active NOTIFY poseChanged)
    Q_PROPERTY(double animPhase READ animPhase NOTIFY animChanged)

    // ---- Config properties (hot-reloaded from xreal-sense config.toml) ----
    Q_PROPERTY(QString style READ style NOTIFY configChanged)
    Q_PROPERTY(QString tracking READ tracking NOTIFY configChanged)
    Q_PROPERTY(double strength READ strength NOTIFY configChanged)
    Q_PROPERTY(bool tileShadows READ tileShadows NOTIFY configChanged)
    Q_PROPERTY(bool invert READ invert NOTIFY configChanged)
    Q_PROPERTY(bool animate READ animate NOTIFY configChanged)
    Q_PROPERTY(double animationSpeed READ animationSpeed NOTIFY configChanged)

    // ---- Live wallpaper & Omarchy theme ----
    Q_PROPERTY(QUrl wallpaperUrl READ wallpaperUrl NOTIFY themeChanged)
    Q_PROPERTY(int wallpaperRev READ wallpaperRev NOTIFY themeChanged)
    Q_PROPERTY(QColor bgColor READ bgColor NOTIFY themeChanged)
    Q_PROPERTY(QColor accentColor READ accentColor NOTIFY themeChanged)
    Q_PROPERTY(QColor cyanColor READ cyanColor NOTIFY themeChanged)
    Q_PROPERTY(QColor fgColor READ fgColor NOTIFY themeChanged)

    // ---- Visible Hyprland window rects on XREAL monitor (for floating-tile cast shadows) ----
    Q_PROPERTY(QVariantList windowRects READ windowRects NOTIFY windowsChanged)
    Q_PROPERTY(QString targetMonitorName READ targetMonitorName NOTIFY monitorChanged)

public:
    explicit ParallaxBackend(bool previewMode = false,
                             const QString &overrideStyle = QString(),
                             QObject *parent = nullptr);
    ~ParallaxBackend() override;

    double offsetX() const { return m_smoothX; }
    double offsetY() const { return m_smoothY; }
    double rollDeg() const { return m_smoothRoll; }
    bool active() const { return m_active; }
    double animPhase() const { return m_animPhase; }

    QString style() const { return m_style; }
    QString tracking() const { return m_tracking; }
    double strength() const { return m_strength; }
    bool tileShadows() const { return m_tileShadows; }
    bool invert() const { return m_invert; }
    bool animate() const { return m_animate; }
    double animationSpeed() const { return m_animationSpeed; }

    QUrl wallpaperUrl() const { return m_wallpaperUrl; }
    int wallpaperRev() const { return m_wallpaperRev; }
    QColor bgColor() const { return m_bgColor; }
    QColor accentColor() const { return m_accentColor; }
    QColor cyanColor() const { return m_cyanColor; }
    QColor fgColor() const { return m_fgColor; }

    QVariantList windowRects() const { return m_windowRects; }
    QString targetMonitorName() const { return m_monName; }

    QScreen *findTargetScreen() const;

signals:
    void poseChanged();
    void animChanged();
    void configChanged();
    void themeChanged();
    void windowsChanged();
    void monitorChanged();

private:
    void loadThemeAndWallpaper();
    void setupWatchers();
    void refreshConfig();
    void refreshHyprlandWindows();
    void connectSenseSocket();
    void connectHyprSocket();
    void handleSenseLine(const QByteArray &line);
    void handleHyprLine(const QByteArray &line);
    void parseConfigJson(const QByteArray &data);
    void parseHyprSnapshot(const QByteArray &monData, const QByteArray &clientsData);
    void populatePreviewDemo();
    void syncAnimTimer();

    bool m_previewMode = false;
    QString m_overrideStyle;

    // Head tracking & spring physics
    QLocalSocket m_senseSocket;
    QByteArray m_senseBuf;
    QTimer m_senseReconnect;
    QElapsedTimer m_poseClock;
    bool m_hasPoseClock = false;
    double m_springYaw = 0.0;
    double m_springPitch = 0.0;
    double m_smoothX = 0.0;
    double m_smoothY = 0.0;
    double m_smoothRoll = 0.0;
    bool m_active = false;
    bool m_connected = false;
    bool m_worn = false;

    // Config
    QString m_style{"wallpaper"};
    QString m_tracking{"spring"};
    double m_strength = 1.0;
    bool m_tileShadows = true;
    bool m_invert = false;
    bool m_animate = true;
    double m_animationSpeed = 0.5;
    double m_animPhase = 0.0;
    QTimer m_animTimer;
    QElapsedTimer m_animClock;
    QProcess m_cfgProc;

    // Theme & wallpaper
    QUrl m_wallpaperUrl;
    int m_wallpaperRev = 0;
    QColor m_bgColor{"#1e1e1e"};
    QColor m_accentColor{"#7daea3"};
    QColor m_cyanColor{"#89b482"};
    QColor m_fgColor{"#d4be98"};
    QFileSystemWatcher m_watcher;

    // Hyprland socket2 + window rect sync
    QLocalSocket m_hyprSocket;
    QByteArray m_hyprBuf;
    QTimer m_hyprDebounce;
    QProcess m_monProc;
    QProcess m_clientsProc;
    QByteArray m_lastMonOut;
    QString m_monName;
    int m_monId = -1;
    double m_monX = 0.0;
    double m_monY = 0.0;
    int m_activeWsId = -1;
    QVariantList m_windowRects;
};
