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
                    property real phase: parallax.animPhase
                    property color accent: parallax.accentColor
                    onDxChanged: requestPaint()
                    onDyChanged: requestPaint()
                    onPhaseChanged: requestPaint()
                    onAccentChanged: requestPaint()
                    onWidthChanged: requestPaint()
                    onHeightChanged: requestPaint()

                    function drawEye(ctx, eyeX, eyeW, ipdShift) {
                        ctx.save()
                        ctx.beginPath()
                        ctx.rect(eyeX, 0, eyeW, height)
                        ctx.clip()

                        var step = 72
                        var ox = (((dx + ipdShift) % step) + step) % step
                        var oy = ((dy % step) + step) % step

                        // Crisp sparse crosshairs on mid-depth plane
                        ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.24).toString()
                        ctx.lineWidth = 1
                        ctx.beginPath()
                        for (var gx = eyeX + ox - step; gx < eyeX + eyeW + step; gx += step) {
                            for (var gy = oy - step; gy < height + step; gy += step) {
                                ctx.moveTo(gx - 4, gy)
                                ctx.lineTo(gx + 4, gy)
                                ctx.moveTo(gx, gy - 4)
                                ctx.lineTo(gx, gy + 4)
                            }
                        }
                        ctx.stroke()

                        // Floating near-plane ambient depth dust motes (2.4x parallax + gentle drift)
                        var nearDx = win.bgDx * 2.4 + ipdShift * 1.4
                        var nearDy = win.bgDy * 2.4
                        for (var i = 0; i < 36; i++) {
                            var sx = ((i * 197.3 + 53) % 1000) / 1000.0 * eyeW
                            var sy = ((i * 353.7 + 91) % 1000) / 1000.0 * height
                            var depth = 0.6 + (i % 4) * 0.35
                            var driftX = Math.sin(phase * 0.7 + i * 1.3) * 14.0 * depth
                            var driftY = -phase * 10.0 * depth
                            var px = eyeX + (((sx + nearDx * depth + driftX) % eyeW + eyeW) % eyeW)
                            var py = ((sy + nearDy * depth + driftY) % height + height) % height
                            var rad = 1.1 + (i % 3) * 0.65
                            var twinkle = 0.8 + 0.2 * Math.sin(phase * 1.8 + i)
                            ctx.fillStyle = Qt.rgba(accent.r, accent.g, accent.b, (0.14 + (i % 3) * 0.08) * twinkle).toString()
                            ctx.beginPath()
                            ctx.arc(px, py, rad, 0, Math.PI * 2)
                            ctx.fill()
                        }

                        ctx.restore()
                    }

                    onPaint: {
                        var ctx = getContext("2d")
                        ctx.clearRect(0, 0, width, height)
                        drawEye(ctx, 0, width, 0)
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
                property real phase: parallax.animPhase
                property color accent: parallax.accentColor
                property color cyan: parallax.cyanColor
                property color fg: parallax.fgColor
                onDxChanged: requestPaint()
                onDyChanged: requestPaint()
                onPhaseChanged: requestPaint()
                onAccentChanged: requestPaint()
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()

                function drawEye(ctx, eyeX, eyeW, ipdShift) {
                    ctx.save()
                    ctx.beginPath()
                    ctx.rect(eyeX, 0, eyeW, height)
                    ctx.clip()

                    // 3 distinct depth planes (far 0.45x, mid 1.15x, near 2.3x) with slow cosmic drift
                    var layers = [
                        { count: 70, factor: 0.45, drift: 4.0,  radius: 1.0, alpha: 0.35, tint: fg },
                        { count: 48, factor: 1.15, drift: 11.0, radius: 1.6, alpha: 0.55, tint: accent },
                        { count: 26, factor: 2.30, drift: 22.0, radius: 2.4, alpha: 0.72, tint: cyan }
                    ]

                    for (var l = 0; l < layers.length; l++) {
                        var cfg = layers[l]
                        for (var i = 0; i < cfg.count; i++) {
                            var seed = (l + 1) * 131 + i
                            var bx = ((seed * 269.73) % 1000) / 1000.0 * eyeW
                            var by = ((seed * 521.41) % 1000) / 1000.0 * height
                            var px = eyeX + (((bx + (dx + ipdShift) * cfg.factor + phase * cfg.drift) % eyeW + eyeW) % eyeW)
                            var py = ((by + dy * cfg.factor - phase * cfg.drift * 0.25) % height + height) % height
                            var twinkle = 0.78 + 0.22 * Math.sin(phase * 1.9 + seed * 0.7)
                            ctx.fillStyle = Qt.rgba(cfg.tint.r, cfg.tint.g, cfg.tint.b, cfg.alpha * twinkle).toString()
                            ctx.beginPath()
                            ctx.arc(px, py, cfg.radius, 0, Math.PI * 2)
                            ctx.fill()
                        }
                    }

                    ctx.restore()
                }

                onPaint: {
                    var ctx = getContext("2d")
                    ctx.fillStyle = "#000000"
                    ctx.fillRect(0, 0, width, height)
                    drawEye(ctx, 0, width, 0)
                }
            }
        }

        // ====================================================================
        // STYLE 4: CYBER HORIZON — ANIMATED 3D PERSPECTIVE FLOOR & CEILING GRID
        // ====================================================================
        Loader {
            active: win.isCyberGrid
            anchors.fill: parent
            sourceComponent: Canvas {
                anchors.fill: parent
                property real dx: win.bgDx
                property real dy: win.bgDy
                property real roll: parallax.rollDeg
                property real phase: parallax.animPhase
                property color bg: parallax.bgColor
                property color accent: parallax.accentColor
                property color cyan: parallax.cyanColor
                onDxChanged: requestPaint()
                onDyChanged: requestPaint()
                onRollChanged: requestPaint()
                onPhaseChanged: requestPaint()
                onAccentChanged: requestPaint()
                onWidthChanged: requestPaint()
                onHeightChanged: requestPaint()

                function drawEye(ctx, eyeX, eyeW, ipdShift) {
                    ctx.save()
                    ctx.beginPath()
                    ctx.rect(eyeX, 0, eyeW, height)
                    ctx.clip()

                    var cx = eyeX + eyeW * 0.5
                    var cy = height * 0.5
                    ctx.translate(cx, cy)
                    ctx.rotate(-roll * Math.PI / 180.0 * 0.5)
                    ctx.translate(-cx, -cy)

                    var vpX = cx + (dx + ipdShift) * 2.2
                    var vpY = cy + dy * 1.9

                    // Subtle breathing horizon glow
                    var pulse = 0.14 + 0.04 * Math.sin(phase * 1.4)
                    var grad = ctx.createLinearGradient(0, vpY - 120, 0, vpY + 120)
                    grad.addColorStop(0.0, "rgba(0,0,0,0)")
                    grad.addColorStop(0.5, Qt.rgba(accent.r, accent.g, accent.b, pulse).toString())
                    grad.addColorStop(1.0, "rgba(0,0,0,0)")
                    ctx.fillStyle = grad
                    ctx.fillRect(eyeX - 120, vpY - 120, eyeW + 240, 240)

                    // Faint distant starlight along horizon band
                    for (var s = 0; s < 24; s++) {
                        var sx = eyeX + (((s * 313.7 + phase * 6.0 + dx * 0.4) % eyeW + eyeW) % eyeW)
                        var sy = vpY + (((s * 179.3) % 140) - 70)
                        var sa = 0.18 + 0.14 * Math.sin(phase * 2.1 + s)
                        ctx.fillStyle = Qt.rgba(cyan.r, cyan.g, cyan.b, sa).toString()
                        ctx.beginPath()
                        ctx.arc(sx, sy, 1.1, 0, Math.PI * 2)
                        ctx.fill()
                    }

                    // Continuous perspective glide along floor & ceiling depth rails
                    var scrollFrac = (phase * 0.85) % 1.0
                    var rows = 12
                    for (var side = -1; side <= 1; side += 2) {
                        var edgeY = side > 0 ? height + 120 : -120
                        var planeColor = side > 0 ? accent : cyan

                        // Horizontal depth lines gliding forward in quadratic perspective
                        for (var r = 0; r < rows; r++) {
                            var u = (r + scrollFrac) / rows
                            var t = u * u
                            var ly = vpY + (edgeY - vpY) * t
                            ctx.strokeStyle = Qt.rgba(planeColor.r, planeColor.g, planeColor.b, 0.06 + 0.36 * t).toString()
                            ctx.lineWidth = 0.9 + 0.7 * t
                            ctx.beginPath()
                            ctx.moveTo(eyeX - 120, ly)
                            ctx.lineTo(eyeX + eyeW + 120, ly)
                            ctx.stroke()
                        }

                        // Converging radial depth rails
                        var cols = 16
                        for (var c = -cols; c <= cols; c++) {
                            var endX = vpX + c * (eyeW / 7.5)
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
                    ctx.moveTo(eyeX - 120, vpY)
                    ctx.lineTo(eyeX + eyeW + 120, vpY)
                    ctx.stroke()

                    ctx.restore()
                }

                onPaint: {
                    var ctx = getContext("2d")
                    ctx.fillStyle = "#000000"
                    ctx.fillRect(0, 0, width, height)
                    drawEye(ctx, 0, width, 0)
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
