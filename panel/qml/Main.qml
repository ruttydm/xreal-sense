import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: win
    visible: true
    width: 760
    height: 640
    minimumWidth: 640
    minimumHeight: 500
    title: "XREAL Control Panel"
    color: backend.bgDark

    property int currentTab: initialTab
    // Only the Telemetry tab shows live pose; everything else is fine at 2 Hz (worn changes
    // arrive as events). A hidden / minimized window drops to 1 Hz.
    readonly property int telemetryHz: !win.visible ? 1 : (currentTab === 3 ? 15 : 2)
    onTelemetryHzChanged: backend.setTelemetryRate(telemetryHz)
    Component.onCompleted: backend.setTelemetryRate(telemetryHz)

    readonly property bool hwInteractive: backend.hwConnected && backend.glassesControlEnabled
    readonly property string wornLabel: {
        if (!backend.connected) return "Disconnected"
        if (backend.wornState === "worn") return "Worn"
        if (backend.wornState === "not_worn") return "Not worn"
        return "Connected"
    }
    readonly property color wornColor: {
        if (!backend.connected) return backend.yellow
        if (backend.wornState === "worn") return backend.green
        return backend.fgMuted
    }

    function fmtSigned(val, decimals) {
        var n = Number(val || 0)
        return (n >= 0 ? "+" : "") + n.toFixed(decimals)
    }

    function colorTempLabel(v) {
        var d = v - 4
        if (d === 0) return "Standard (4 / 8)"
        if (d < 0) return "Warm " + d + " (" + v + " / 8)"
        return "Cool +" + d + " (" + v + " / 8)"
    }

    function currentPreset() {
        var s = backend.stillGyroRms
        if (Math.abs(s - 0.0014) < 0.00015) return "strict"
        if (Math.abs(s - 0.0016) < 0.00015 && backend.offDelaySecs >= 7.5) return "reclined"
        if (Math.abs(s - 0.0022) < 0.0002) return "normal"
        return ""
    }

    function currentScaleKey() {
        var s = backend.displayScale
        var opts = ["1", "1.25", "1.333", "1.5"]
        for (var i = 0; i < opts.length; i++) {
            if (Math.abs(s - parseFloat(opts[i])) < 0.01) return opts[i]
        }
        return ""
    }

    Shortcut { sequence: "Escape"; onActivated: win.close() }
    Shortcut { sequence: "Ctrl+R"; onActivated: backend.refreshAll() }
    Shortcut { sequence: "Ctrl+1"; onActivated: win.currentTab = 0 }
    Shortcut { sequence: "Ctrl+2"; onActivated: win.currentTab = 1 }
    Shortcut { sequence: "Ctrl+3"; onActivated: win.currentTab = 2 }
    Shortcut { sequence: "Ctrl+4"; onActivated: win.currentTab = 3 }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // ---- Top Header ----------------------------------------------------
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 68
            color: backend.bg

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: backend.border
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                spacing: 12

                // Glasses badge
                Rectangle {
                    implicitWidth: 40
                    implicitHeight: 40
                    radius: 10
                    color: Qt.rgba(backend.accent.r, backend.accent.g, backend.accent.b, 0.16)
                    border.width: 1
                    border.color: Qt.rgba(backend.accent.r, backend.accent.g, backend.accent.b, 0.35)

                    Text {
                        anchors.centerIn: parent
                        text: "\u{F02AA}"
                        color: backend.accent
                        font.family: "JetBrainsMono Nerd Font"
                        font.pixelSize: 20
                    }
                }

                // Title & live mode subtitle
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    RowLayout {
                        spacing: 8
                        Text {
                            text: backend.productName || "XREAL 1S"
                            color: backend.fg
                            font.pixelSize: 16
                            font.bold: true
                        }

                        // Live Worn / Disconnected pill
                        Rectangle {
                            implicitWidth: statusPillRow.implicitWidth + 14
                            implicitHeight: 21
                            radius: 10.5
                            color: Qt.rgba(win.wornColor.r, win.wornColor.g, win.wornColor.b, 0.16)
                            border.width: 1
                            border.color: Qt.rgba(win.wornColor.r, win.wornColor.g, win.wornColor.b, 0.4)

                            RowLayout {
                                id: statusPillRow
                                anchors.centerIn: parent
                                spacing: 5
                                Rectangle {
                                    width: 6
                                    height: 6
                                    radius: 3
                                    color: win.wornColor
                                }
                                Text {
                                    text: win.wornLabel
                                    color: win.wornColor
                                    font.pixelSize: 11
                                    font.bold: true
                                }
                            }
                        }

                        // Active profile pill
                        Rectangle {
                            visible: backend.activeProfileName !== ""
                            implicitWidth: profPillText.implicitWidth + 14
                            implicitHeight: 21
                            radius: 10.5
                            color: Qt.rgba(backend.accent.r, backend.accent.g, backend.accent.b, 0.14)
                            border.width: 1
                            border.color: Qt.rgba(backend.accent.r, backend.accent.g, backend.accent.b, 0.3)

                            Text {
                                id: profPillText
                                anchors.centerIn: parent
                                text: backend.activeProfileName
                                color: backend.accent
                                font.pixelSize: 11
                                font.weight: Font.Medium
                            }
                        }
                    }

                    Text {
                        text: {
                            var parts = []
                            if (backend.displayConnected) {
                                parts.push(backend.displayAspect + " · " + backend.displayWidth + "×" + backend.displayHeight + " @ " + backend.displayRefresh + " Hz")
                            }
                            if (backend.connected && backend.imuHz > 0) {
                                parts.push("IMU " + backend.imuHz.toFixed(0) + " Hz")
                            }
                            if (backend.hwConnected && backend.chipTempC > 0) {
                                parts.push("X1 " + backend.chipTempC.toFixed(0) + "°C")
                            }
                            return parts.length > 0 ? parts.join("  ·  ") : "Glasses unplugged — automation & profiles remain editable"
                        }
                        color: backend.fgMuted
                        font.pixelSize: 11
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                }

                ActionButton {
                    text: "Recenter"
                    compact: true
                    interactive: backend.connected || backend.hwConnected
                    onClicked: backend.recenter()
                }

                ActionButton {
                    text: "Refresh"
                    compact: true
                    onClicked: backend.refreshAll()
                }
            }
        }

        // ---- Segmented Navigation Bar --------------------------------------
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 46
            color: backend.bg

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: backend.border
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                spacing: 6

                Repeater {
                    model: [
                        { label: "Optics & Spatial" },
                        { label: "Profiles" },
                        { label: "Sense & Automation" },
                        { label: "Telemetry & Info" }
                    ]
                    delegate: Rectangle {
                        required property int index
                        required property var modelData
                        readonly property bool active: win.currentTab === index
                        Layout.fillWidth: true
                        implicitHeight: 32
                        radius: 7
                        color: active ? backend.surfaceAlt : (tabMa.containsMouse ? backend.surface : "transparent")
                        border.width: active ? 1 : 0
                        border.color: backend.border

                        RowLayout {
                            anchors.centerIn: parent
                            spacing: 6
                            Rectangle {
                                visible: active
                                width: 6
                                height: 6
                                radius: 3
                                color: backend.accent
                            }
                            Text {
                                text: modelData.label
                                color: active ? backend.fg : backend.fgMuted
                                font.pixelSize: 12
                                font.bold: active
                            }
                        }

                        MouseArea {
                            id: tabMa
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: win.currentTab = index
                        }
                    }
                }
            }
        }

        // ---- Scrollable Tab Content ----------------------------------------
        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: win.currentTab

            // ================================================================
            // TAB 0: OPTICS & SPATIAL
            // ================================================================
            Flickable {
                contentWidth: width
                contentHeight: tab0Col.implicitHeight + 32
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                ColumnLayout {
                    id: tab0Col
                    width: parent.width - 36
                    x: 18
                    y: 16
                    spacing: 14

                    // Offline / disabled notice banner
                    Rectangle {
                        visible: !win.hwInteractive
                        Layout.fillWidth: true
                        implicitHeight: noticeText.implicitHeight + 20
                        radius: 8
                        color: Qt.rgba(backend.yellow.r, backend.yellow.g, backend.yellow.b, 0.12)
                        border.width: 1
                        border.color: Qt.rgba(backend.yellow.r, backend.yellow.g, backend.yellow.b, 0.35)

                        Text {
                            id: noticeText
                            anchors.fill: parent
                            anchors.margins: 10
                            wrapMode: Text.WordWrap
                            color: backend.yellow
                            font.pixelSize: 12
                            text: !backend.hwConnected
                                ? "Glasses are currently disconnected. Plug in your XREAL 1S to adjust live optics & spatial settings. Automation & Profiles stay fully editable."
                                : "Hardware control is disabled in Sense & Automation (glasses_control.enabled = false). Enable it there to write settings to the glasses."
                        }
                    }

                    // ---- Optics Card ----
                    Card {
                        title: "Optics"

                        StepSlider {
                            label: "Brightness"
                            minimum: 0
                            maximum: backend.brightnessMax
                            value: backend.brightness
                            valueText: previewValue + " / " + maximum
                            leftHint: "Min"
                            rightHint: "Max"
                            interactive: win.hwInteractive
                            onCommitted: function(v) { backend.setGlasses("brightness", String(v)) }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            RowLayout {
                                Layout.fillWidth: true
                                Text {
                                    text: "Electrochromic Dimming"
                                    color: backend.fg
                                    font.pixelSize: 13
                                    font.weight: Font.Medium
                                }
                                Item { Layout.fillWidth: true }
                                Text {
                                    text: (backend.hwConnected && backend.dimmerRaw > 0) ? ("Level " + backend.dimmerRaw + "/255") : ""
                                    color: backend.fgMuted
                                    font.family: "JetBrainsMono Nerd Font"
                                    font.pixelSize: 11
                                }
                            }
                            SegmentedBar {
                                interactive: win.hwInteractive
                                value: backend.dimmer
                                options: [
                                    { value: "clear", label: "Clear" },
                                    { value: "shade", label: "Shade" },
                                    { value: "theater", label: "Theater" }
                                ]
                                onSelected: function(v) { backend.setGlasses("dimmer", v) }
                            }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        StepSlider {
                            label: "Color Temperature"
                            minimum: 0
                            maximum: backend.colorTempMax
                            value: backend.colorTemp
                            valueText: win.colorTempLabel(previewValue)
                            leftHint: "Warmer"
                            centerHint: "Standard"
                            rightHint: "Cooler"
                            interactive: win.hwInteractive
                            onCommitted: function(v) { backend.setGlasses("color-temp", String(v)) }
                        }
                    }

                    // ---- Spatial Screen Card ----
                    Card {
                        title: "Spatial Screen (X1)"
                        headerExtra: [
                            ActionButton {
                                text: "Recenter View"
                                compact: true
                                interactive: win.hwInteractive
                                onClicked: backend.recenter()
                            }
                        ]

                        StepSlider {
                            visible: backend.screenAdjustable
                            label: "Screen Size"
                            minimum: backend.screenSizeMin
                            maximum: backend.screenSizeMax
                            tickEvery: 10
                            value: backend.screenSizePct
                            valueText: previewValue + "%" + (backend.inchesPerSizePct > 0
                                ? " · " + Math.round(previewValue * backend.inchesPerSizePct) + "\"" : "")
                            leftHint: "Smaller"
                            centerHint: "100% fills your view"
                            rightHint: "Larger"
                            interactive: win.hwInteractive
                            onCommitted: function(v) { backend.setGlasses("size", String(v)) }
                        }

                        StepSlider {
                            visible: backend.screenAdjustable
                            label: "Screen Distance"
                            minimum: backend.screenDistanceMinDm
                            maximum: backend.screenDistanceMaxDm
                            tickEvery: 10
                            value: backend.screenDistanceDm
                            valueText: (previewValue / 10).toFixed(1) + " m"
                            leftHint: "Closer"
                            centerHint: "In 2D, closer also looks larger"
                            rightHint: "Farther"
                            interactive: win.hwInteractive
                            onCommitted: function(v) { backend.setGlasses("distance", (v / 10).toFixed(1)) }
                        }

                        Rectangle { visible: backend.screenAdjustable; Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "UltraWide Mode (21:9)"
                            description: "Switch between 16:10 (1920×1200@120) and 21:9 ultrawide (2560×1080@90). Briefly reconnects display (~2s)."
                            checked: backend.ultrawide
                            interactive: win.hwInteractive
                            onToggled: function(v) { backend.setGlasses("ultrawide", v ? "on" : "off") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "Stabilizer"
                            description: "Smooths micro-jitter and walking vibration in Follow mode."
                            checked: backend.stabilizer
                            interactive: win.hwInteractive
                            onToggled: function(v) { backend.setGlasses("stabilizer", v ? "on" : "off") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Input Mode"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: win.hwInteractive
                                value: backend.mode3d ? "3d" : "2d"
                                options: [
                                    { value: "2d", label: "2D Standard" },
                                    { value: "3d", label: "3D Side-by-Side" }
                                ]
                                onSelected: function(v) { backend.setGlasses("mode-3d", v === "3d" ? "on" : "off") }
                            }
                        }
                    }

                    // ---- 3D Parallax Desktop (Hyprland) Card ----
                    Card {
                        title: "3D Parallax Desktop (Hyprland)"
                        subtitle: "Head-tracked multi-plane depth behind crisp 120 Hz Hyprland tiles (XREAL display only; auto-stops when unplugged)."

                        ToggleRow {
                            label: "Enable 3D Parallax layer"
                            description: "Runs GPU LayerBottom parallax behind your windows driven by 60 Hz IMU tracking"
                            checked: backend.parallaxEnabled
                            onToggled: function(v) { backend.setConfig("parallax.enabled", v ? "true" : "false") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Background Depth Style"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: backend.parallaxEnabled
                                value: backend.parallaxStyle
                                options: [
                                    { value: "wallpaper", label: "Wallpaper" },
                                    { value: "wallpaper_grid", label: "Wallpaper + Grid" },
                                    { value: "void_stars", label: "Void Stars" },
                                    { value: "cyber_grid", label: "Cyber Horizon" }
                                ]
                                onSelected: function(v) { backend.setConfig("parallax.style", v) }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Head-Tracking Feel"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: backend.parallaxEnabled
                                value: backend.parallaxTracking
                                options: [
                                    { value: "spring", label: "Spring (Drift-Free)" },
                                    { value: "anchor", label: "Anchor-Locked" }
                                ]
                                onSelected: function(v) { backend.setConfig("parallax.tracking", v) }
                            }
                        }

                        StepSlider {
                            label: "Depth Strength"
                            minimum: 2
                            maximum: 20
                            value: Math.round(backend.parallaxStrength * 10)
                            valueText: (previewValue / 10).toFixed(1) + "×"
                            leftHint: "Subtle"
                            centerHint: "Balanced"
                            rightHint: "Deep"
                            interactive: backend.parallaxEnabled
                            onCommitted: function(v) { backend.setConfig("parallax.strength", (v / 10).toFixed(1)) }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "Floating-tile cast shadows"
                            description: "Draw soft head-shifted drop shadows beneath Hyprland windows (active & floating tiles elevate higher)"
                            checked: backend.parallaxTileShadows
                            interactive: backend.parallaxEnabled
                            onToggled: function(v) { backend.setConfig("parallax.tile_shadows", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Floating glass boost"
                            description: "Opt-in wider gaps (8/18 px), 10 px rounding, and subtle inactive translucency while active (restored when off)"
                            checked: backend.parallaxFloatingGlass
                            interactive: backend.parallaxEnabled
                            onToggled: function(v) { backend.setConfig("parallax.floating_glass", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Invert parallax direction"
                            description: "Swap 'window into world' vs 'floating canvas' feel"
                            checked: backend.parallaxInvert
                            interactive: backend.parallaxEnabled
                            onToggled: function(v) { backend.setConfig("parallax.invert", v ? "true" : "false") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "Animate background"
                            description: "Subtle forward glide on Cyber Horizon, cosmic drift on Void Stars, floating dust on Wallpaper + Grid"
                            checked: backend.parallaxAnimate
                            interactive: backend.parallaxEnabled
                            onToggled: function(v) { backend.setConfig("parallax.animate", v ? "true" : "false") }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Animation Speed"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: backend.parallaxEnabled && backend.parallaxAnimate
                                value: {
                                    var s = backend.parallaxAnimationSpeed
                                    if (s <= 0.35) return "0.25"
                                    if (s <= 0.75) return "0.5"
                                    return "1.0"
                                }
                                options: [
                                    { value: "0.25", label: "Calm" },
                                    { value: "0.5", label: "Smooth" },
                                    { value: "1.0", label: "Energetic" }
                                ]
                                onSelected: function(v) { backend.setConfig("parallax.animation_speed", v) }
                            }
                        }
                    }

                    // ---- Display & Screens Card (xreal) ----
                    Card {
                        title: "Display & Screens"
                        subtitle: backend.displayConnected
                            ? ("Desktop feels like " + backend.displayLogical.replace("x", "×") + " on Hyprland")
                            : "Connect glasses to adjust display scale & refresh rate"

                        ToggleRow {
                            label: "Laptop screen"
                            description: "Keep the built-in display on beside the glasses"
                            checked: backend.displayLaptop
                            interactive: backend.displayConnected
                            onToggled: backend.setDisplay(["laptop", "toggle"])
                        }

                        ToggleRow {
                            label: "Mirror"
                            description: "Mirror the laptop display onto the glasses"
                            checked: backend.displayMirror
                            interactive: backend.displayConnected
                            onToggled: backend.setDisplay(["mirror", "toggle"])
                        }

                        ToggleRow {
                            label: "Glasses only on connect"
                            description: "Turn the laptop screen off automatically when glasses connect or are put on"
                            checked: backend.displayAuto
                            interactive: true
                            onToggled: backend.setDisplay(["auto", "toggle"])
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 14

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Text { text: "Scale"; color: backend.fg; font.pixelSize: 12; font.weight: Font.Medium }
                                SegmentedBar {
                                    interactive: backend.displayConnected
                                    value: win.currentScaleKey()
                                    options: [
                                        { value: "1", label: "1×" },
                                        { value: "1.25", label: "1.25×" },
                                        { value: "1.333", label: "1.33×" },
                                        { value: "1.5", label: "1.5×" }
                                    ]
                                    onSelected: function(v) { backend.setDisplay(["scale", v]) }
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Text { text: "Refresh Rate"; color: backend.fg; font.pixelSize: 12; font.weight: Font.Medium }
                                SegmentedBar {
                                    interactive: backend.displayConnected
                                    value: backend.displayRatePref
                                    options: {
                                        var o = [{ value: "max", label: "Auto" }]
                                        for (var i = 0; i < backend.displayRates.length; i++) {
                                            var r = backend.displayRates[i]
                                            o.push({ value: String(r), label: r + " Hz" })
                                        }
                                        return o
                                    }
                                    onSelected: function(v) { backend.setDisplay(["rate", v]) }
                                }
                            }
                        }
                    }

                    // ---- Power & Sleep Card ----
                    Card {
                        title: "Power & Sleep"

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Auto Shutdown"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: win.hwInteractive
                                value: backend.autoShutdown
                                options: [
                                    { value: "30s", label: "30s" },
                                    { value: "5m", label: "5m" },
                                    { value: "10m", label: "10m" },
                                    { value: "20m", label: "20m" },
                                    { value: "1h", label: "1h" },
                                    { value: "never", label: "Never" }
                                ]
                                onSelected: function(v) { backend.setGlasses("auto-shutdown", v) }
                            }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "Proximity Auto-Sleep"
                            description: "On-glasses optical proximity sleep when removed from your head"
                            checked: backend.proximitySleep
                            interactive: win.hwInteractive
                            onToggled: function(v) { backend.setGlasses("proximity-sleep", v ? "on" : "off") }
                        }
                    }
                }
            }

            // ================================================================
            // TAB 1: PROFILES
            // ================================================================
            Flickable {
                contentWidth: width
                contentHeight: tab1Col.implicitHeight + 32
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                ColumnLayout {
                    id: tab1Col
                    width: parent.width - 36
                    x: 18
                    y: 16
                    spacing: 14

                    // ---- Create / Snapshot Profile Card ----
                    Card {
                        title: "Save Current Live Settings as Profile"
                        subtitle: "Captures brightness, dimming, color temp, spatial mode, display scale/rate, and automation toggles into ~/.config/xreal-sense/profiles.toml."

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 10

                            Rectangle {
                                Layout.preferredWidth: 210
                                implicitHeight: 34
                                radius: 7
                                color: backend.bg
                                border.width: 1
                                border.color: nameField.activeFocus ? backend.accent : backend.border

                                TextInput {
                                    id: nameField
                                    anchors.fill: parent
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 10
                                    verticalAlignment: TextInput.AlignVCenter
                                    color: backend.fg
                                    selectionColor: backend.accent
                                    selectedTextColor: backend.bgDark
                                    font.pixelSize: 13
                                    clip: true
                                    onAccepted: saveNewProfile()

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: Text.AlignVCenter
                                        text: "Profile name (e.g. Theater)"
                                        color: backend.fgMuted
                                        font.pixelSize: 12
                                        visible: !nameField.text && !nameField.activeFocus
                                    }
                                }
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: 34
                                radius: 7
                                color: backend.bg
                                border.width: 1
                                border.color: descField.activeFocus ? backend.accent : backend.border

                                TextInput {
                                    id: descField
                                    anchors.fill: parent
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 10
                                    verticalAlignment: TextInput.AlignVCenter
                                    color: backend.fg
                                    selectionColor: backend.accent
                                    selectedTextColor: backend.bgDark
                                    font.pixelSize: 13
                                    clip: true
                                    onAccepted: saveNewProfile()

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: Text.AlignVCenter
                                        text: "Optional note (e.g. Reclined movie setup)"
                                        color: backend.fgMuted
                                        font.pixelSize: 12
                                        visible: !descField.text && !descField.activeFocus
                                    }
                                }
                            }

                            ActionButton {
                                text: "Save Profile"
                                primary: true
                                onClicked: saveNewProfile()
                            }
                        }

                        function saveNewProfile() {
                            if (nameField.text.trim() === "") return
                            backend.saveProfile(nameField.text, descField.text)
                            nameField.text = ""
                            descField.text = ""
                        }
                    }

                    // ---- Saved Profiles List ----
                    Text {
                        text: "SAVED PROFILES (" + backend.profiles.length + ")"
                        color: backend.fgMuted
                        font.pixelSize: 11
                        font.bold: true
                        font.letterSpacing: 0.9
                    }

                    Rectangle {
                        visible: backend.profiles.length === 0
                        Layout.fillWidth: true
                        implicitHeight: 68
                        radius: 10
                        color: backend.surface
                        border.width: 1
                        border.color: backend.border
                        Text {
                            anchors.centerIn: parent
                            text: "No profiles saved yet. Save your current settings above."
                            color: backend.fgMuted
                            font.pixelSize: 12
                        }
                    }

                    Repeater {
                        model: backend.profiles
                        delegate: Rectangle {
                            required property var modelData
                            readonly property bool isActive: modelData.id === backend.activeProfile
                            Layout.fillWidth: true
                            implicitHeight: profCol.implicitHeight + 26
                            radius: 10
                            color: backend.surface
                            border.width: isActive ? 1.5 : 1
                            border.color: isActive ? backend.accent : backend.border

                            ColumnLayout {
                                id: profCol
                                anchors {
                                    left: parent.left
                                    right: parent.right
                                    top: parent.top
                                    margins: 13
                                }
                                spacing: 10

                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 2
                                        RowLayout {
                                            spacing: 8
                                            Text {
                                                text: modelData.name
                                                color: backend.fg
                                                font.pixelSize: 14
                                                font.bold: true
                                            }
                                            Rectangle {
                                                visible: isActive
                                                implicitWidth: activeLbl.implicitWidth + 12
                                                implicitHeight: 19
                                                radius: 9.5
                                                color: Qt.rgba(backend.accent.r, backend.accent.g, backend.accent.b, 0.18)
                                                Text {
                                                    id: activeLbl
                                                    anchors.centerIn: parent
                                                    text: "Active"
                                                    color: backend.accent
                                                    font.pixelSize: 10
                                                    font.bold: true
                                                }
                                            }
                                        }
                                        Text {
                                            visible: modelData.description !== ""
                                            text: modelData.description
                                            color: backend.fgMuted
                                            font.pixelSize: 11
                                            elide: Text.ElideRight
                                            Layout.fillWidth: true
                                        }
                                    }

                                    ActionButton {
                                        text: isActive ? "Re-Apply" : "Apply"
                                        primary: !isActive
                                        compact: true
                                        onClicked: backend.applyProfile(modelData.id)
                                    }
                                    ActionButton {
                                        text: "Update Live"
                                        compact: true
                                        onClicked: backend.saveProfile(modelData.name, modelData.description, modelData.id)
                                    }
                                    ActionButton {
                                        text: "Delete"
                                        danger: true
                                        compact: true
                                        onClicked: backend.deleteProfile(modelData.id)
                                    }
                                }

                                Flow {
                                    Layout.fillWidth: true
                                    spacing: 6
                                    Repeater {
                                        model: modelData.chips || []
                                        delegate: Rectangle {
                                            required property string modelData
                                            implicitWidth: chipTxt.implicitWidth + 14
                                            implicitHeight: 22
                                            radius: 6
                                            color: backend.bg
                                            border.width: 1
                                            border.color: backend.border
                                            Text {
                                                id: chipTxt
                                                anchors.centerIn: parent
                                                text: modelData
                                                color: backend.fgMuted
                                                font.family: "JetBrainsMono Nerd Font"
                                                font.pixelSize: 10
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // ================================================================
            // TAB 2: SENSE & AUTOMATION
            // ================================================================
            Flickable {
                contentWidth: width
                contentHeight: tab2Col.implicitHeight + 32
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                ColumnLayout {
                    id: tab2Col
                    width: parent.width - 36
                    x: 18
                    y: 16
                    spacing: 14

                    Card {
                        title: "Worn Detection"
                        subtitle: "Changes save to ~/.config/xreal-sense/config.toml and hot-reload into the daemon immediately."

                        ToggleRow {
                            label: "Enable worn detection"
                            description: "Detect on-head micro-motion vs resting still on a desk or armrest"
                            checked: backend.wornEnabled
                            onToggled: function(v) { backend.setConfig("worn.enabled", v ? "true" : "false") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            RowLayout {
                                Layout.fillWidth: true
                                Text {
                                    text: "Motion Sensitivity Preset"
                                    color: backend.fg
                                    font.pixelSize: 13
                                    font.weight: Font.Medium
                                }
                                Item { Layout.fillWidth: true }
                                Text {
                                    text: "still_gyro_rms = " + backend.stillGyroRms.toFixed(4) + " rad/s"
                                    color: backend.fgMuted
                                    font.family: "JetBrainsMono Nerd Font"
                                    font.pixelSize: 11
                                }
                            }
                            SegmentedBar {
                                interactive: backend.wornEnabled
                                value: win.currentPreset()
                                options: [
                                    { value: "strict", label: "Strict (Desk)" },
                                    { value: "normal", label: "Normal (Default)" },
                                    { value: "reclined", label: "Reclined Chair" }
                                ]
                                onSelected: function(v) { backend.setConfig("worn.preset", v) }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6
                            Text {
                                text: "Take-Off Delay"
                                color: backend.fg
                                font.pixelSize: 13
                                font.weight: Font.Medium
                            }
                            SegmentedBar {
                                interactive: backend.wornEnabled
                                value: String(Math.round(backend.offDelaySecs))
                                options: [
                                    { value: "3", label: "3 s" },
                                    { value: "5", label: "5 s" },
                                    { value: "8", label: "8 s" },
                                    { value: "10", label: "10 s" },
                                    { value: "15", label: "15 s" }
                                ]
                                onSelected: function(v) { backend.setConfig("worn.off_delay_secs", v) }
                            }
                        }
                    }

                    Card {
                        title: "On Take-Off Actions"

                        ToggleRow {
                            label: "Lock screen"
                            description: "Run omarchy system lock when glasses are set down"
                            checked: backend.lockScreen
                            interactive: backend.wornEnabled
                            onToggled: function(v) { backend.setConfig("actions.on_take_off.lock_screen", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Pause media"
                            description: "Pause active players via playerctl / MPRIS2"
                            checked: backend.pauseMedia
                            interactive: backend.wornEnabled
                            onToggled: function(v) { backend.setConfig("actions.on_take_off.pause_media", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Turn laptop screen on"
                            description: "Wake the built-in display via xreal laptop on"
                            checked: backend.laptopScreenOn
                            interactive: backend.wornEnabled
                            onToggled: function(v) { backend.setConfig("actions.on_take_off.laptop_screen_on", v ? "true" : "false") }
                        }
                    }

                    Card {
                        title: "On Put-On & Smart Automation"

                        ToggleRow {
                            label: "Turn laptop screen off (if auto enabled)"
                            description: "Runs xreal laptop off when glasses are put back on and mirror mode is off"
                            checked: backend.laptopScreenOffIfAuto
                            interactive: backend.wornEnabled
                            onToggled: function(v) { backend.setConfig("actions.on_put_on.laptop_screen_off_if_auto", v ? "true" : "false") }
                        }

                        Rectangle { Layout.fillWidth: true; height: 1; color: backend.border; opacity: 0.6 }

                        ToggleRow {
                            label: "Smart Idle Inhibit"
                            description: "Keep screensaver & idle lock off while actively wearing glasses (crash-safe; respects manual Stay Awake)"
                            checked: backend.idleInhibit
                            onToggled: function(v) { backend.setConfig("idle.inhibit_while_worn", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Audio Follow-Me"
                            description: "Route PipeWire output to XREAL Bose speakers on put-on and restore laptop speakers on take-off (never overrides Bluetooth/AirPlay/headphones)"
                            checked: backend.audioFollowMe
                            onToggled: function(v) { backend.setConfig("audio.follow_me", v ? "true" : "false") }
                        }

                        ToggleRow {
                            label: "Also switch microphone to glasses"
                            description: "Keep off to continue using the MacBook built-in mic array"
                            checked: backend.audioSwitchMic
                            interactive: backend.audioFollowMe
                            onToggled: function(v) { backend.setConfig("audio.switch_mic", v ? "true" : "false") }
                        }
                    }

                    Card {
                        title: "Hardware Control Safety"

                        ToggleRow {
                            label: "Allow safe port 52999 hardware controls"
                            description: "Only display, optics, spatial, sleep, and recenter RPCs are allowlisted. Firmware, reboot, shutdown, storage, and audio protocol writes are permanently excluded."
                            checked: backend.glassesControlEnabled
                            onToggled: function(v) { backend.setConfig("glasses_control.enabled", v ? "true" : "false") }
                        }
                    }
                }
            }

            // ================================================================
            // TAB 3: TELEMETRY & INFO
            // ================================================================
            Flickable {
                contentWidth: width
                contentHeight: tab3Col.implicitHeight + 32
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

                ColumnLayout {
                    id: tab3Col
                    width: parent.width - 36
                    x: 18
                    y: 16
                    spacing: 14

                    // ---- Live Head Orientation ----
                    Card {
                        title: "Live Head Orientation (15 Hz Socket)"
                        headerExtra: [
                            ActionButton {
                                text: "Recenter"
                                compact: true
                                interactive: backend.connected
                                onClicked: backend.recenter()
                            },
                            ActionButton {
                                text: "Recalibrate Gyro"
                                compact: true
                                interactive: backend.connected
                                onClicked: backend.recalibrate()
                            }
                        ]

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 16

                            // Compact Artificial Horizon & Yaw Reticle
                            Rectangle {
                                implicitWidth: 112
                                implicitHeight: 112
                                radius: 56
                                color: backend.bg
                                border.width: 1
                                border.color: backend.border
                                clip: true

                                Canvas {
                                    id: horizonCanvas
                                    anchors.fill: parent
                                    property real p: backend.relPitch
                                    property real r: backend.relRoll
                                    property real yDeg: backend.relYaw
                                    // Skip repaints while this tab (or the window) isn't on screen.
                                    readonly property bool live: visible && win.currentTab === 3
                                    onPChanged: if (live) requestPaint()
                                    onRChanged: if (live) requestPaint()
                                    onYDegChanged: if (live) requestPaint()
                                    onLiveChanged: if (live) requestPaint()

                                    onPaint: {
                                        var ctx = getContext("2d")
                                        ctx.clearRect(0, 0, width, height)
                                        var cx = width / 2
                                        var cy = height / 2

                                        ctx.save()
                                        ctx.translate(cx, cy)
                                        ctx.rotate(-r * Math.PI / 180)
                                        var pitchPx = Math.max(-36, Math.min(36, p * 1.1))

                                        // Horizon line
                                        ctx.strokeStyle = backend.accent.toString()
                                        ctx.lineWidth = 2
                                        ctx.beginPath()
                                        ctx.moveTo(-48, pitchPx)
                                        ctx.lineTo(48, pitchPx)
                                        ctx.stroke()

                                        // Pitch ticks
                                        ctx.strokeStyle = backend.border.toString()
                                        ctx.lineWidth = 1
                                        for (var t = -20; t <= 20; t += 20) {
                                            if (t === 0) continue
                                            ctx.beginPath()
                                            ctx.moveTo(-14, pitchPx + t)
                                            ctx.lineTo(14, pitchPx + t)
                                            ctx.stroke()
                                        }
                                        ctx.restore()

                                        // Yaw dot along outer rim
                                        var yawRad = (yDeg - 90) * Math.PI / 180
                                        var rx = cx + Math.cos(yawRad) * 46
                                        var ry = cy + Math.sin(yawRad) * 46
                                        ctx.fillStyle = backend.green.toString()
                                        ctx.beginPath()
                                        ctx.arc(rx, ry, 4, 0, Math.PI * 2)
                                        ctx.fill()

                                        // Center reticle
                                        ctx.strokeStyle = backend.fg.toString()
                                        ctx.lineWidth = 1.5
                                        ctx.beginPath()
                                        ctx.arc(cx, cy, 4, 0, Math.PI * 2)
                                        ctx.stroke()
                                    }
                                }
                            }

                            // Numeric orientation grid
                            GridLayout {
                                Layout.fillWidth: true
                                columns: 3
                                columnSpacing: 10
                                rowSpacing: 8

                                Repeater {
                                    model: [
                                        { title: "YAW", val: win.fmtSigned(backend.yaw, 1) + "°", sub: "rel " + win.fmtSigned(backend.relYaw, 1) + "°" },
                                        { title: "PITCH", val: win.fmtSigned(backend.pitch, 1) + "°", sub: "rel " + win.fmtSigned(backend.relPitch, 1) + "°" },
                                        { title: "ROLL", val: win.fmtSigned(backend.roll, 1) + "°", sub: "rel " + win.fmtSigned(backend.relRoll, 1) + "°" }
                                    ]
                                    delegate: Rectangle {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        implicitHeight: 68
                                        radius: 8
                                        color: backend.bg
                                        border.width: 1
                                        border.color: backend.border

                                        ColumnLayout {
                                            anchors.centerIn: parent
                                            spacing: 2
                                            Text {
                                                Layout.alignment: Qt.AlignHCenter
                                                text: modelData.title
                                                color: backend.fgMuted
                                                font.pixelSize: 10
                                                font.bold: true
                                                font.letterSpacing: 0.8
                                            }
                                            Text {
                                                Layout.alignment: Qt.AlignHCenter
                                                text: backend.connected ? modelData.val : "--"
                                                color: backend.fg
                                                font.family: "JetBrainsMono Nerd Font"
                                                font.pixelSize: 18
                                                font.bold: true
                                            }
                                            Text {
                                                Layout.alignment: Qt.AlignHCenter
                                                text: backend.connected ? modelData.sub : ""
                                                color: backend.fgMuted
                                                font.family: "JetBrainsMono Nerd Font"
                                                font.pixelSize: 10
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // ---- Live Worn Motion Meter ----
                    Card {
                        title: "Worn Motion Detector (Live)"
                        subtitle: "50 ms bucket-averaged gyro RMS vs dead-still threshold (" + backend.stillGyroRms.toFixed(4) + " rad/s). Resting on a desk sits well left of the yellow tick; worn sits to the right."

                        // Visual threshold bar (0 .. 0.030 rad/s log-curved scale for clarity around 0.0022)
                        Item {
                            Layout.fillWidth: true
                            implicitHeight: 34

                            function toFrac(val) {
                                var clamped = Math.max(0, Math.min(0.05, val))
                                return Math.sqrt(clamped / 0.05)
                            }

                            readonly property real valFrac: toFrac(backend.gyroRms)
                            readonly property real threshFrac: toFrac(backend.stillGyroRms)

                            Rectangle {
                                id: meterBg
                                anchors.left: parent.left
                                anchors.right: parent.right
                                y: 8
                                height: 14
                                radius: 7
                                color: backend.bg
                                border.width: 1
                                border.color: backend.border
                                clip: true

                                Rectangle {
                                    width: Math.max(4, parent.width * parent.parent.valFrac)
                                    height: parent.height
                                    radius: 7
                                    color: backend.gyroRms > backend.stillGyroRms ? backend.green : backend.fgMuted
                                    Behavior on width { NumberAnimation { duration: 90 } }
                                }
                            }

                            // Threshold tick marker
                            Rectangle {
                                x: Math.max(2, Math.min(parent.width - 4, parent.width * parent.threshFrac - 1))
                                y: 3
                                width: 2
                                height: 24
                                radius: 1
                                color: backend.yellow
                            }
                        }

                        GridLayout {
                            Layout.fillWidth: true
                            columns: 3
                            columnSpacing: 8
                            rowSpacing: 8

                            Repeater {
                                model: [
                                    { k: "50ms Gyro RMS", v: backend.gyroRms.toFixed(4) + " rad/s" },
                                    { k: "Raw 1kHz RMS", v: backend.rawGyroRms.toFixed(4) + " rad/s" },
                                    { k: "Accel Std-Dev", v: backend.accelStd.toFixed(4) + " m/s²" },
                                    { k: "Excursion", v: backend.angleExcursionDeg.toFixed(2) + " °/s" },
                                    { k: "Still Timer", v: backend.stillSecs.toFixed(1) + " / " + backend.offDelaySecs.toFixed(0) + " s" },
                                    { k: "IMU Stream", v: backend.imuHz.toFixed(1) + " Hz" }
                                ]
                                delegate: Rectangle {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    implicitHeight: 46
                                    radius: 7
                                    color: backend.bg
                                    border.width: 1
                                    border.color: backend.border
                                    ColumnLayout {
                                        anchors.fill: parent
                                        anchors.margins: 7
                                        spacing: 1
                                        Text { text: modelData.k; color: backend.fgMuted; font.pixelSize: 10 }
                                        Text {
                                            text: backend.connected ? modelData.v : "--"
                                            color: backend.fg
                                            font.family: "JetBrainsMono Nerd Font"
                                            font.pixelSize: 12
                                            font.bold: true
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // ---- Device & Firmware Details ----
                    Card {
                        title: "Device, Firmware & Thermal"

                        GridLayout {
                            Layout.fillWidth: true
                            columns: 2
                            columnSpacing: 16
                            rowSpacing: 6

                            Repeater {
                                model: [
                                    { k: "Product", v: backend.hwConnected ? backend.productName : (backend.connected ? backend.deviceProduct : "Disconnected") },
                                    { k: "Serial ID", v: backend.hwConnected ? backend.serialId : "--" },
                                    { k: "Hardware Rev", v: backend.hwConnected ? backend.hwVersion : "--" },
                                    { k: "SW Version", v: backend.hwConnected ? backend.swVersion : "--" },
                                    { k: "System Firmware", v: backend.hwConnected ? backend.systemVersion : "--" },
                                    { k: "DSP Version", v: backend.hwConnected ? backend.dspVersion : "--" },
                                    { k: "USB Link", v: backend.connected ? (backend.deviceInterface + " → " + backend.devicePeer) : "--" },
                                    { k: "Audio Protocol", v: backend.hwConnected ? (backend.audioProtocol + " (read-only · amp " + backend.ampVolumePct + "%)") : "--" },
                                    { k: "X1 Chip Temp", v: backend.hwConnected ? (backend.chipTempC.toFixed(1) + " °C") : "--" },
                                    { k: "IMU Temp", v: backend.connected ? (backend.imuTempC.toFixed(1) + " °C" + (backend.calibrated ? " · cal ok" : "")) : "--" }
                                ]
                                delegate: RowLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    Text {
                                        text: modelData.k
                                        color: backend.fgMuted
                                        font.pixelSize: 11
                                        Layout.preferredWidth: 110
                                    }
                                    Text {
                                        text: modelData.v || "--"
                                        color: backend.fg
                                        font.family: "JetBrainsMono Nerd Font"
                                        font.pixelSize: 11
                                        elide: Text.ElideRight
                                        Layout.fillWidth: true
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- Floating Toast Notification ---------------------------------------
    Rectangle {
        visible: backend.toastText !== ""
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: 16
        implicitWidth: Math.min(parent.width - 32, toastLabel.implicitWidth + 24)
        implicitHeight: toastLabel.implicitHeight + 16
        radius: 8
        color: backend.toastIsError ? backend.red : backend.surfaceAlt
        border.width: 1
        border.color: backend.toastIsError ? backend.red : backend.accent

        Text {
            id: toastLabel
            anchors.centerIn: parent
            text: backend.toastText
            color: backend.toastIsError ? backend.bgDark : backend.fg
            font.pixelSize: 12
            font.weight: Font.Medium
        }
    }
}
