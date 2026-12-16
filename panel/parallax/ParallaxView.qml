import QtQuick

Window {
    id: win
    visible: previewMode
    color: "#000000"
    title: "XREAL 3D Parallax Preview"

    // Max pixel shift for the primary background plane at offset == ±1.0
    readonly property real maxShiftX: Math.min(width * 0.055, 58) * parallax.strength
    readonly property real maxShiftY: Math.min(height * 0.055, 42) * parallax.strength
    readonly property real bgDx: -parallax.offsetX * maxShiftX
    readonly property real bgDy: parallax.offsetY * maxShiftY

    readonly property bool isWallpaper: parallax.style === "wallpaper" || parallax.style === "wallpaper_grid"
    readonly property bool showGridOverlay: parallax.style === "wallpaper_grid"
    readonly property bool isVoidStars: parallax.style === "void_stars"
    readonly property bool isCyberGrid: parallax.style === "cyber_grid"

    Item {
        id: scene
        anchors.fill: parent
        clip: true

        // ====================================================================
        // STYLE 1 & 2: LIVE OMARCHY WALLPAPER PARALLAX (+ OPTIONAL DEPTH GRID)
        // ====================================================================
        Item {
            visible: win.isWallpaper
            anchors.fill: parent

            // Overscanned wallpaper plane (1.16x) so edges never clip even at strength=2.0
            Image {
                id: wpImg
                readonly property real overscan: 1.18
                width: parent.width * overscan
                height: parent.height * overscan
                x: (parent.width - width) * 0.5 + win.bgDx
                y: (parent.height - height) * 0.5 + win.bgDy
                source: parallax.wallpaperUrl.toString() !== ""
                    ? (parallax.wallpaperUrl.toString() + "?rev=" + parallax.wallpaperRev)
                    : ""
                sourceSize.width: Math.max(1920, Math.ceil(win.width * 1.25))
                sourceSize.height: Math.max(1080, Math.ceil(win.height * 1.25))
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                smooth: true
                mipmap: false
                cache: false
            }

            // Subtle ambient edge vignette for micro-OLED depth focus
            Rectangle {
                anchors.fill: parent
                gradient: Gradient {
                    GradientStop { position: 0.0; color: Qt.rgba(0, 0, 0, 0.28) }
                    GradientStop { position: 0.18; color: Qt.rgba(0, 0, 0, 0.04) }
                    GradientStop { position: 0.82; color: Qt.rgba(0, 0, 0, 0.04) }
                    GradientStop { position: 1.0; color: Qt.rgba(0, 0, 0, 0.34) }
                }
            }

            // Mid-depth ambient micro-grid + dust motes plane (1.85x parallax!) for wallpaper_grid
            Loader {
                active: win.showGridOverlay
                anchors.fill: parent
                sourceComponent: Canvas {
                    anchors.fill: parent
                    property real dx: win.bgDx * 1.85
                    property real dy: win.bgDy * 1.85
                    property color accent: parallax.accentColor
                    onDxChanged: requestPaint()
                    onDyChanged: requestPaint()
                    onAccentChanged: requestPaint()
                    onWidthChanged: requestPaint()
                    onHeightChanged: requestPaint()

                    onPaint: {
                        var ctx = getContext("2d")
                        ctx.clearRect(0, 0, width, height)
                        var step = 72
                        var ox = ((dx % step) + step) % step
                        var oy = ((dy % step) + step) % step

                        // Crisp sparse crosshairs on mid-depth plane
                        ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.24).toString()
                        ctx.lineWidth = 1
                        ctx.beginPath()
                        for (var gx = ox - step; gx < width + step; gx += step) {
                            for (var gy = oy - step; gy < height + step; gy += step) {
                                ctx.moveTo(gx - 4, gy)
                                ctx.lineTo(gx + 4, gy)
                                ctx.moveTo(gx, gy - 4)
                                ctx.lineTo(gx, gy + 4)
                            }
                        }
                        ctx.stroke()

                        // Floating near-plane ambient depth dust motes (2.4x parallax)
                        var nearDx = win.bgDx * 2.4
                        var nearDy = win.bgDy * 2.4
                        for (var i = 0; i < 36; i++) {
                            var sx = ((i * 197.3 + 53) % 1000) / 1000.0 * width
                            var sy = ((i * 353.7 + 91) % 1000) / 1000.0 * height
                            var depth = 0.6 + (i % 4) * 0.35
                            var px = ((sx + nearDx * depth) % width + width) % width
                            var py = ((sy + nearDy * depth) % height + height) % height
                            var rad = 1.1 + (i % 3) * 0.65
                            ctx.fillStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.14 + (i % 3) * 0.08).toString()
                            ctx.beginPath()
                            ctx.arc(px, py, rad, 0, Math.PI * 2)
                            ctx.fill()
                        }
                    }
                }
            }
        }

        // ====================================================================
        // STYLE 3: SPATIAL VOID — 3-LAYER 3D STARFIELD ON PURE #000000 OLED
        // (Pure #000000 is optically transparent on birdbath Micro-OLEDs!)
        // ====================================================================
        Loader {
            active: win.isVoidStars
            anchors.fill: parent
            sourceComponent: Canvas {
                anchors.fill: parent
                property real dx: win.bgDx
                property real dy: win.bgDy
                property color accent: parallax.accentColor
                property color cyan: parallax.cyanColor
                property color fg: parallax.fgColor
                onDxChanged: requestPaint()
                onDyChanged: requestPaint()
                onAccentChanged: requestPaint()
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()

                onPaint: {
                    var ctx = getContext("2d")
                    ctx.fillStyle = "#000000"
                    ctx.fillRect(0, 0, width, height)

                    // 3 distinct depth planes (far 0.45x, mid 1.15x, near 2.3x)
                    var layers = [
                        { count: 70, factor: 0.45, radius: 1.0, alpha: 0.35, tint: fg },
                        { count: 48, factor: 1.15, radius: 1.6, alpha: 0.55, tint: accent },
                        { count: 26, factor: 2.30, radius: 2.4, alpha: 0.72, tint: cyan }
                    ]

                    for (var l = 0; l < layers.length; l++) {
                        var cfg = layers[l]
                        for (var i = 0; i < cfg.count; i++) {
                            var seed = (l + 1) * 131 + i
                            var bx = ((seed * 269.73) % 1000) / 1000.0 * width
                            var by = ((seed * 521.41) % 1000) / 1000.0 * height
                            var px = ((bx + dx * cfg.factor) % width + width) % width
                            var py = ((by + dy * cfg.factor) % height + height) % height
                            ctx.fillStyle = Qt.rgba(cfg.tint.r, cfg.tint.g, cfg.tint.b, cfg.alpha).toString()
                            ctx.beginPath()
                            ctx.arc(px, py, cfg.radius, 0, Math.PI * 2)
                            ctx.fill()
                        }
                    }
                }
            }
        }

        // ====================================================================
        // STYLE 4: CYBER HORIZON — 3D PERSPECTIVE FLOOR & CEILING GRID
        // ====================================================================
        Loader {
            active: win.isCyberGrid
            anchors.fill: parent
            sourceComponent: Canvas {
                anchors.fill: parent
                property real dx: win.bgDx
                property real dy: win.bgDy
                property real roll: parallax.rollDeg
                property color bg: parallax.bgColor
                property color accent: parallax.accentColor
                property color cyan: parallax.cyanColor
                onDxChanged: requestPaint()
                onDyChanged: requestPaint()
                onRollChanged: requestPaint()
                onAccentChanged: requestPaint()
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()

                onPaint: {
                    var ctx = getContext("2d")
                    ctx.fillStyle = "#000000"
                    ctx.fillRect(0, 0, width, height)

                    ctx.save()
                    ctx.translate(width * 0.5, height * 0.5)
                    ctx.rotate(-roll * Math.PI / 180.0 * 0.5)
                    ctx.translate(-width * 0.5, -height * 0.5)

                    var vpX = width * 0.5 + dx * 2.2
                    var vpY = height * 0.5 + dy * 1.9

                    // Soft horizon glow
                    var grad = ctx.createLinearGradient(0, vpY - 120, 0, vpY + 120)
                    grad.addColorStop(0.0, "rgba(0,0,0,0)")
                    grad.addColorStop(0.5, Qt.rgba(accent.r, accent.g, accent.b, 0.16).toString())
                    grad.addColorStop(1.0, "rgba(0,0,0,0)")
                    ctx.fillStyle = grad
                    ctx.fillRect(-100, vpY - 120, width + 200, 240)

                    // Draw floor (below horizon) and ceiling (above horizon) perspective planes
                    for (var side = -1; side <= 1; side += 2) {
                        var edgeY = side > 0 ? height + 120 : -120
                        var planeColor = side > 0 ? accent : cyan

                        // Horizontal depth lines (quadratic perspective spacing)
                        for (var r = 1; r <= 12; r++) {
                            var t = Math.pow(r / 12.0, 2.0)
                            var ly = vpY + (edgeY - vpY) * t
                            ctx.strokeStyle = Qt.rgba(planeColor.r, planeColor.g, planeColor.b, 0.08 + 0.34 * t).toString()
                            ctx.lineWidth = 1.0 + 0.6 * t
                            ctx.beginPath()
                            ctx.moveTo(-120, ly)
                            ctx.lineTo(width + 120, ly)
                            ctx.stroke()
                        }

                        // Converging radial depth rails
                        var cols = 16
                        for (var c = -cols; c <= cols; c++) {
                            var endX = vpX + c * (width / 7.5)
                            ctx.strokeStyle = Qt.rgba(planeColor.r, planeColor.g, planeColor.b, 0.24).toString()
                            ctx.lineWidth = 1.0
                            ctx.beginPath()
                            ctx.moveTo(vpX, vpY)
                            ctx.lineTo(endX, edgeY)
                            ctx.stroke()
                        }
                    }

                    // Crisp horizon line
                    ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.55).toString()
                    ctx.lineWidth = 1.5
                    ctx.beginPath()
                    ctx.moveTo(-120, vpY)
                    ctx.lineTo(width + 120, vpY)
                    ctx.stroke()

                    ctx.restore()
                }
            }
        }

        // ====================================================================
        // FLOATING-TILE CAST DROP SHADOWS (ON MOVING BACKGROUND, BEHIND TILES)
        // Shifts opposite the background plane so every Hyprland tile looks
        // physically suspended above the 3D background!
        // ====================================================================
        Repeater {
            model: parallax.tileShadows ? parallax.windowRects : []
            delegate: Item {
                required property var modelData
                readonly property real elevation: modelData.floating ? 1.85 : (modelData.active ? 1.35 : 0.95)
                readonly property real shDx: parallax.offsetX * Math.min(28, 16 * parallax.strength) * elevation
                readonly property real shDy: -parallax.offsetY * Math.min(22, 13 * parallax.strength) * elevation + 6 * elevation
                readonly property real baseX: modelData.x + shDx
                readonly property real baseY: modelData.y + shDy
                readonly property real baseW: modelData.w
                readonly property real baseH: modelData.h

                // 3-tier feathered GPU shadow quad (fast, crisp, zero shader compilation overhead)
                Rectangle {
                    x: baseX - 18 * elevation
                    y: baseY - 14 * elevation
                    width: baseW + 36 * elevation
                    height: baseH + 30 * elevation
                    radius: 22
                    color: Qt.rgba(0, 0, 0, 0.14 * Math.min(1.3, elevation))
                }
                Rectangle {
                    x: baseX - 10 * elevation
                    y: baseY - 7 * elevation
                    width: baseW + 20 * elevation
                    height: baseH + 16 * elevation
                    radius: 15
                    color: Qt.rgba(0, 0, 0, 0.22 * Math.min(1.25, elevation))
                }
                Rectangle {
                    x: baseX - 4 * elevation
                    y: baseY - 2 * elevation
                    width: baseW + 8 * elevation
                    height: baseH + 6 * elevation
                    radius: 10
                    color: Qt.rgba(0, 0, 0, 0.30)
                }

                // In preview mode only, draw sleek mock frosted glass panes over the cast shadows
                // so we can visually verify the exact 3D floating-tile depth effect!
                Rectangle {
                    visible: previewMode
                    x: modelData.x
                    y: modelData.y
                    width: modelData.w
                    height: modelData.h
                    radius: 10
                    color: Qt.rgba(parallax.bgColor.r, parallax.bgColor.g, parallax.bgColor.b, modelData.active ? 0.88 : 0.78)
                    border.width: modelData.active ? 2 : 1
                    border.color: modelData.active ? parallax.accentColor : Qt.rgba(parallax.fgColor.r, parallax.fgColor.g, parallax.fgColor.b, 0.25)

                    Text {
                        anchors.centerIn: parent
                        text: modelData.active ? "Active Hyprland Tile (Elevated)" : "Background Hyprland Tile"
                        color: parallax.fgColor
                        font.pixelSize: 14
                        font.bold: modelData.active
                    }
                }
            }
        }
    }
}
