import QtQuick

Window {
    id: win
    visible: previewMode
    color: "#000000"
    title: "XREAL 1S Full-SBS 3D Test (3840x1080)"

    // Interactive state
    property int sceneMode: 1          // 1 = 3D Desktop Z-Stack, 2 = Hologram Lab, 3 = Optical Calibration
    property int bgMode: 0             // 0 = Cyber Horizon, 1 = Void Stars, 2 = Pure #000000 AR Void
    property real depthGain: 1.0       // 0.0 .. 2.5
    property bool flatBypass: false    // Space toggles instant 2D <-> 3D A/B compare
    property real effectiveGain: flatBypass ? 0.0 : depthGain
    property int secondsLeft: stereoTimeoutSecs

    readonly property real dpr: Math.max(1.0, win.screen ? win.screen.devicePixelRatio : 1.0)
    // Convert physical pixel disparity (total crossed +d px across 1920px eye) to logical per-eye shift
    function eyeShiftLogical(baseDispPx, eyeSign) {
        // Crossed (+disp): Left eye (+1) shifts RIGHT (+), Right eye (-1) shifts LEFT (-)
        return (baseDispPx * effectiveGain * 0.5 * eyeSign) / dpr
    }

    function fmtSigned(px) {
        var v = Math.round(px * 10) / 10
        return (v > 0 ? "+" : "") + v + "px"
    }

    // Countdown safety timer (auto-exits cleanly if > 0; press T to cancel/disable)
    Timer {
        interval: 1000
        running: !previewMode && win.secondsLeft > 0
        repeat: true
        onTriggered: {
            win.secondsLeft -= 1
            if (win.secondsLeft <= 0) {
                Qt.quit()
            }
        }
    }

    // Smooth 60 FPS phase for hologram rotation & ambient motion
    property real animTime: 0.0
    Timer {
        interval: 16
        running: true
        repeat: true
        onTriggered: {
            win.animTime += 0.016
            stereoCanvas.requestPaint()
        }
    }

    Item {
        id: keyRoot
        anchors.fill: parent
        focus: true
        Component.onCompleted: forceActiveFocus()

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onPressed: (mouse) => {
                keyRoot.forceActiveFocus()
                if (mouse.button === Qt.RightButton) {
                    win.sceneMode = (win.sceneMode % 3) + 1
                    stereoCanvas.requestPaint()
                }
            }
        }

        Keys.onPressed: (event) => {
            if (event.key === Qt.Key_Escape || event.key === Qt.Key_Q) {
                Qt.quit()
                event.accepted = true
            } else if (event.key === Qt.Key_1) {
                win.sceneMode = 1
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_2) {
                win.sceneMode = 2
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_3) {
                win.sceneMode = 3
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_Space) {
                win.flatBypass = !win.flatBypass
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_Up || event.key === Qt.Key_Plus || event.key === Qt.Key_Equal) {
                win.flatBypass = false
                win.depthGain = Math.min(2.5, Math.round((win.depthGain + 0.25) * 100) / 100)
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_Down || event.key === Qt.Key_Minus) {
                win.flatBypass = false
                win.depthGain = Math.max(0.0, Math.round((win.depthGain - 0.25) * 100) / 100)
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_G) {
                win.bgMode = (win.bgMode + 1) % 3
                stereoCanvas.requestPaint()
                event.accepted = true
            } else if (event.key === Qt.Key_T) {
                win.secondsLeft = win.secondsLeft > 0 ? 0 : 180
                event.accepted = true
            }
        }

        // Single GPU-backed Canvas drawing exact Left [0..W/2] and Right [W/2..W] binocular halves
        Canvas {
            id: stereoCanvas
            anchors.fill: parent
            renderTarget: Canvas.FramebufferObject
            renderStrategy: Canvas.Threaded

            onWidthChanged: requestPaint()
            onHeightChanged: requestPaint()

            function drawBackgroundEye(ctx, eyeX, eyeW, eyeH, eyeSign) {
                if (win.bgMode === 2) {
                    // Pure #000000 AR void (0 nits transparent on Micro-OLED)
                    return
                }

                var accent = parallax.accentColor
                var cyan = parallax.cyanColor
                var fg = parallax.fgColor
                var dx = -parallax.offsetX * Math.min(eyeW * 0.04, 42)
                var dy = parallax.offsetY * Math.min(eyeH * 0.04, 30)
                var z0Shift = win.eyeShiftLogical(-4.0, eyeSign)

                if (win.bgMode === 1) {
                    // 3-layer true binocular stereo starfield
                    var layers = [
                        { count: 55, disp: -6.0, factor: 0.45, drift: 4.0,  rad: 1.0, alpha: 0.35, col: fg },
                        { count: 38, disp: -2.0, factor: 1.0,  drift: 10.0, rad: 1.5, alpha: 0.55, col: accent },
                        { count: 22, disp: +3.0, factor: 1.8,  drift: 18.0, rad: 2.2, alpha: 0.72, col: cyan }
                    ]
                    for (var l = 0; l < layers.length; l++) {
                        var cfg = layers[l]
                        var sh = win.eyeShiftLogical(cfg.disp, eyeSign)
                        for (var i = 0; i < cfg.count; i++) {
                            var seed = (l + 1) * 131 + i
                            var bx = ((seed * 269.73) % 1000) / 1000.0 * eyeW
                            var by = ((seed * 521.41) % 1000) / 1000.0 * eyeH
                            var px = eyeX + (((bx + dx * cfg.factor + sh + win.animTime * cfg.drift) % eyeW + eyeW) % eyeW)
                            var py = ((by + dy * cfg.factor - win.animTime * cfg.drift * 0.2) % eyeH + eyeH) % eyeH
                            var tw = 0.78 + 0.22 * Math.sin(win.animTime * 1.9 + seed)
                            ctx.fillStyle = Qt.rgba(cfg.col.r, cfg.col.g, cfg.col.b, cfg.alpha * tw).toString()
                            ctx.beginPath()
                            ctx.arc(px, py, cfg.rad, 0, Math.PI * 2)
                            ctx.fill()
                        }
                    }
                    return
                }

                // Default bgMode === 0: True Binocular Perspective Cyber Horizon
                var cx = eyeX + eyeW * 0.5
                var cy = eyeH * 0.5
                var vpX = cx + dx * 1.6 + z0Shift * 1.5
                var vpY = cy + dy * 1.4

                var pulse = 0.14 + 0.04 * Math.sin(win.animTime * 1.3)
                var grad = ctx.createLinearGradient(0, vpY - 90, 0, vpY + 90)
                grad.addColorStop(0.0, "rgba(0,0,0,0)")
                grad.addColorStop(0.5, Qt.rgba(accent.r, accent.g, accent.b, pulse).toString())
                grad.addColorStop(1.0, "rgba(0,0,0,0)")
                ctx.fillStyle = grad
                ctx.fillRect(eyeX, vpY - 90, eyeW, 180)

                var scrollFrac = (win.animTime * 0.42) % 1.0
                var rows = 11
                for (var side = -1; side <= 1; side += 2) {
                    var edgeY = side > 0 ? eyeH + 60 : -60
                    var pCol = side > 0 ? accent : cyan
                    for (var r = 0; r < rows; r++) {
                        var u = (r + scrollFrac) / rows
                        var t = u * u
                        var ly = vpY + (edgeY - vpY) * t
                        ctx.strokeStyle = Qt.rgba(pCol.r, pCol.g, pCol.b, 0.06 + 0.34 * t).toString()
                        ctx.lineWidth = 0.85 + 0.65 * t
                        ctx.beginPath()
                        ctx.moveTo(eyeX, ly)
                        ctx.lineTo(eyeX + eyeW, ly)
                        ctx.stroke()
                    }
                    // Radial floor/ceiling rails: vanish at recessed vpX, end near viewer with positive stereo shift!
                    var nearShift = win.eyeShiftLogical(+6.0, eyeSign)
                    for (var c = -12; c <= 12; c++) {
                        var endX = cx + c * (eyeW / 6.5) + nearShift
                        ctx.strokeStyle = Qt.rgba(pCol.r, pCol.g, pCol.b, 0.22).toString()
                        ctx.lineWidth = 1.0
                        ctx.beginPath()
                        ctx.moveTo(vpX, vpY)
                        ctx.lineTo(endX, edgeY)
                        ctx.stroke()
                    }
                }

                ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.5).toString()
                ctx.lineWidth = 1.3
                ctx.beginPath()
                ctx.moveTo(eyeX, vpY)
                ctx.lineTo(eyeX + eyeW, vpY)
                ctx.stroke()
            }

            function drawRoundedRect(ctx, x, y, w, h, r) {
                ctx.beginPath()
                ctx.moveTo(x + r, y)
                ctx.lineTo(x + w - r, y)
                ctx.quadraticCurveTo(x + w, y, x + w, y + r)
                ctx.lineTo(x + w, y + h - r)
                ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h)
                ctx.lineTo(x + r, y + h)
                ctx.quadraticCurveTo(x, y + h, x, y + h - r)
                ctx.lineTo(x, y + r)
                ctx.quadraticCurveTo(x, y, x + r, y)
                ctx.closePath()
            }

            // =================================================================
            // SCENE 1: 3D HYPRLAND DESKTOP Z-STACK PREVIEW
            // =================================================================
            function drawSceneDesktop(ctx, eyeX, eyeW, eyeH, eyeSign) {
                var accent = parallax.accentColor
                var cyan = parallax.cyanColor
                var fg = parallax.fgColor
                var unit = eyeH / 864.0
                var pad = Math.round(28 * unit)
                var topBarH = Math.round(30 * unit)
                var hudH = Math.round(74 * unit)

                // --- Z1: INACTIVE LEFT TERMINAL (0 px focal plane) ---
                {
                    var sh1 = win.eyeShiftLogical(0.0, eyeSign)
                    var wx = eyeX + pad + sh1
                    var wy = pad + topBarH + Math.round(14 * unit)
                    var ww = Math.round((eyeW - pad * 2 - 18 * unit) * 0.45)
                    var wh = eyeH - wy - hudH - Math.round(24 * unit)

                    ctx.fillStyle = "rgba(8, 12, 16, 0.88)"
                    drawRoundedRect(ctx, wx, wy, ww, wh, 10)
                    ctx.fill()
                    ctx.strokeStyle = "rgba(148, 163, 184, 0.35)"
                    ctx.lineWidth = 1.2
                    ctx.stroke()

                    ctx.save()
                    drawRoundedRect(ctx, wx + 1, wy + 1, ww - 2, wh - 2, 9)
                    ctx.clip()

                    // Header bar
                    ctx.fillStyle = "rgba(148, 163, 184, 0.12)"
                    ctx.fillRect(wx + 1, wy + 1, ww - 2, Math.round(28 * unit))
                    ctx.fillStyle = "#94a3b8"
                    ctx.font = "bold " + Math.max(9, Math.round(12 * unit)) + "px monospace"
                    ctx.fillText("Z1 · INACTIVE TILE  [0px · 4.00m focal plane]", wx + 12, wy + Math.round(19 * unit))

                    var logs = [
                        "$ xreal-sense status --stereo",
                        "output:   DP-1  3840x1080 @ 60.00 Hz (Full-SBS)",
                        "per-eye:  1920x1080 native (1:1 pixel sharp)",
                        "imu:      1399 Hz · 0 dropped · worn=true",
                        "optics:   Panum comfort budget < 0.40 deg",
                        "",
                        "[xreal-parallax] stereo mode active",
                        "[apple-dcp]      pixel_clock 297.0 MHz locked",
                        "[hypr-sbs]       CFunctionHook=stub on aarch64",
                        "[hypr-sbs]       using EventBus RENDER_POST_MIRROR",
                        "",
                        "Compare Z1 (this window) vs Z2 (right window):",
                        "  • Z1 sits flat on the optical screen plane.",
                        "  • Z2 floats ~60 cm CLOSER toward your eyes.",
                        "  • Z3 bar & HUD float ~90 cm closer.",
                        "",
                        "Press SPACE to flash 2D <-> 3D instantly!"
                    ]
                    ctx.font = Math.max(9, Math.round(12 * unit)) + "px monospace"
                    for (var i = 0; i < logs.length; i++) {
                        var ly = wy + Math.round((52 + i * 22) * unit)
                        if (ly > wy + wh - 12) break
                        ctx.fillStyle = i === 0 ? accent.toString() : (i >= 11 ? "#cbd5e1" : "#94a3b8")
                        ctx.fillText(logs[i], wx + 14, ly)
                    }
                    ctx.restore()
                }

                // --- Z2: ACTIVE RIGHT EDITOR (+6 px crossed disparity -> floats closer!) ---
                {
                    var sh2 = win.eyeShiftLogical(6.0, eyeSign)
                    var leftW = Math.round((eyeW - pad * 2 - 18 * unit) * 0.45)
                    var wx2 = eyeX + pad + leftW + Math.round(18 * unit) + sh2
                    var wy2 = pad + topBarH + Math.round(14 * unit)
                    var ww2 = eyeW - pad * 2 - leftW - Math.round(18 * unit)
                    var wh2 = eyeH - wy2 - hudH - Math.round(24 * unit)

                    // Deep drop shadow offset behind the floating plane
                    ctx.fillStyle = "rgba(0, 0, 0, 0.65)"
                    drawRoundedRect(ctx, wx2 + 8, wy2 + 10, ww2, wh2, 10)
                    ctx.fill()

                    ctx.fillStyle = "rgba(4, 9, 13, 0.94)"
                    drawRoundedRect(ctx, wx2, wy2, ww2, wh2, 10)
                    ctx.fill()
                    ctx.strokeStyle = accent.toString()
                    ctx.lineWidth = 2.0
                    ctx.stroke()

                    ctx.save()
                    drawRoundedRect(ctx, wx2 + 1, wy2 + 1, ww2 - 2, wh2 - 2, 9)
                    ctx.clip()

                    ctx.fillStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.16).toString()
                    ctx.fillRect(wx2 + 1, wy2 + 1, ww2 - 2, Math.round(28 * unit))
                    ctx.fillStyle = accent.toString()
                    ctx.font = "bold " + Math.max(9, Math.round(12 * unit)) + "px monospace"
                    ctx.fillText("Z2 · ACTIVE EDITOR  [" + win.fmtSigned(6.0 * win.effectiveGain) + " · floats forward!]", wx2 + 12, wy2 + Math.round(19 * unit))

                    var code = [
                        "// hypr-xreal-sbs.so — ARM64 Hyprland 0.57.2",
                        "void onRenderStage(const SRenderStageEvent& ev) {",
                        "  if (ev.stage != RENDER_POST_MIRROR) return;",
                        "  if (ev.monitor->m_name != \"DP-1\")   return;",
                        "",
                        "  const int eyeW = ev.monitor->m_pixelSize.x / 2;",
                        "  for (int eye = 0; eye < 2; ++eye) {",
                        "    const float sign = (eye == 0) ? +1.f : -1.f;",
                        "    const int   ox   = eye * eyeW;",
                        "    for (auto& layer : sceneBackToFront) {",
                        "      float shift = layer.disparityPx * 0.5f * sign;",
                        "      gl->renderTexture(ctx, layer.tex, {",
                        "        ox + layer.x + shift, layer.y, layer.w, layer.h",
                        "      });",
                        "    }",
                        "  }",
                        "}"
                    ]
                    ctx.font = Math.max(9, Math.round(12 * unit)) + "px monospace"
                    for (var c = 0; c < code.length; c++) {
                        var cy = wy2 + Math.round((52 + c * 22) * unit)
                        if (cy > wy2 + wh2 - 12) break
                        ctx.fillStyle = c === 0 ? "#64748b" : (c === 1 || c === 6 || c === 9 ? cyan.toString() : fg.toString())
                        ctx.fillText(code[c], wx2 + 14, cy)
                    }
                    ctx.restore()

                    // --- Z4: FLOATING 3D RETICLE / CURSOR (+14 px crossed!) ---
                    var sh4 = win.eyeShiftLogical(14.0, eyeSign)
                    var rx = eyeX + pad + leftW + Math.round(18 * unit) + ww2 * 0.76 + sh4
                    var ry = wy2 + wh2 * 0.66 + Math.sin(win.animTime * 2.2) * 8 * unit

                    ctx.strokeStyle = "#f59e0b"
                    ctx.lineWidth = 2.0
                    ctx.beginPath()
                    ctx.arc(rx, ry, Math.round(18 * unit), 0, Math.PI * 2)
                    ctx.stroke()
                    ctx.beginPath()
                    ctx.moveTo(rx - 24 * unit, ry); ctx.lineTo(rx - 9 * unit, ry)
                    ctx.moveTo(rx + 9 * unit, ry);  ctx.lineTo(rx + 24 * unit, ry)
                    ctx.moveTo(rx, ry - 24 * unit); ctx.lineTo(rx, ry - 9 * unit)
                    ctx.moveTo(rx, ry + 9 * unit);  ctx.lineTo(rx, ry + 24 * unit)
                    ctx.stroke()
                    ctx.fillStyle = "#f59e0b"
                    ctx.font = "bold " + Math.max(9, Math.round(10 * unit)) + "px monospace"
                    ctx.fillText("Z4 [" + win.fmtSigned(14.0 * win.effectiveGain) + "]", rx + 22 * unit, ry + 4)
                }

                // --- Z3: TOP BAR (+10 px crossed) ---
                {
                    var sh3 = win.eyeShiftLogical(10.0, eyeSign)
                    var bx = eyeX + pad + sh3
                    var by = Math.round(16 * unit)
                    var bw = eyeW - pad * 2
                    ctx.fillStyle = "rgba(6, 12, 16, 0.92)"
                    drawRoundedRect(ctx, bx, by, bw, topBarH, 8)
                    ctx.fill()
                    ctx.strokeStyle = Qt.rgba(cyan.r, cyan.g, cyan.b, 0.7).toString()
                    ctx.lineWidth = 1.5
                    ctx.stroke()

                    ctx.fillStyle = cyan.toString()
                    ctx.font = "bold " + Math.max(9, Math.round(12 * unit)) + "px monospace"
                    ctx.textAlign = "left"
                    ctx.fillText("Z3 · OMARCHY BAR  [" + win.fmtSigned(10.0 * win.effectiveGain) + "]", bx + 14, by + Math.round(19 * unit))
                    ctx.fillStyle = win.flatBypass ? "#f59e0b" : accent.toString()
                    ctx.textAlign = "right"
                    var modeTag = win.flatBypass ? "FLAT 2D BYPASS (0.00x)" : ("FULL-SBS 3D  GAIN " + win.depthGain.toFixed(2) + "x")
                    ctx.fillText(modeTag, bx + bw - 14, by + Math.round(19 * unit))
                    ctx.textAlign = "left"
                }
            }

            // =================================================================
            // SCENE 2: TRUE DUAL-CAMERA 3D HOLOGRAM LAB (TESSERACT + ORBITS)
            // =================================================================
            function drawSceneHologram(ctx, eyeX, eyeW, eyeH, eyeSign) {
                var accent = parallax.accentColor
                var cyan = parallax.cyanColor
                var fg = parallax.fgColor
                var cx = eyeX + eyeW * 0.5
                var cy = eyeH * 0.47
                var unit = eyeH / 864.0

                // True dual-camera off-axis perspective projection:
                // Viewer at z = -camDist, screen plane at z = 0.
                // Left camera = -eyeSep/2, Right camera = +eyeSep/2.
                var camDist = 620.0 * unit
                var eyeSep = 54.0 * unit * win.effectiveGain
                var camX = (eyeSign > 0 ? -0.5 : +0.5) * eyeSep

                var rotY = win.animTime * 0.55 + parallax.offsetX * 0.65
                var rotX = 0.35 + Math.sin(win.animTime * 0.35) * 0.22 - parallax.offsetY * 0.55

                function project3D(x, y, z) {
                    // Rotate Y then X
                    var cy1 = Math.cos(rotY), sy1 = Math.sin(rotY)
                    var rx = x * cy1 + z * sy1
                    var rz = -x * sy1 + z * cy1

                    var cx1 = Math.cos(rotX), sx1 = Math.sin(rotX)
                    var ry = y * cx1 - rz * sx1
                    var rz2 = y * sx1 + rz * cx1

                    // Shift entire hologram forward (negative Z = closer to your eyes than screen!)
                    var zWorld = rz2 - 120.0 * unit
                    var k = camDist / Math.max(80.0, camDist + zWorld)
                    var sx = cx + camX + (rx - camX) * k
                    var sy = cy + ry * k
                    return { x: sx, y: sy, z: zWorld, k: k }
                }

                // 1. Outer wireframe cube (radius 130)
                var R = 132.0 * unit
                var cubeVerts = [
                    [-R,-R,-R], [R,-R,-R], [R,R,-R], [-R,R,-R],
                    [-R,-R, R], [R,-R, R], [R,R, R], [-R,R, R]
                ]
                var cubeEdges = [
                    [0,1],[1,2],[2,3],[3,0],
                    [4,5],[5,6],[6,7],[7,4],
                    [0,4],[1,5],[2,6],[3,7]
                ]
                var pCube = []
                for (var i = 0; i < cubeVerts.length; i++) {
                    pCube.push(project3D(cubeVerts[i][0], cubeVerts[i][1], cubeVerts[i][2]))
                }
                for (var e = 0; e < cubeEdges.length; e++) {
                    var a = pCube[cubeEdges[e][0]]
                    var b = pCube[cubeEdges[e][1]]
                    var depthAlpha = Math.max(0.25, Math.min(1.0, (a.k + b.k) * 0.5 - 0.15))
                    ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, depthAlpha).toString()
                    ctx.lineWidth = Math.max(1.2, ((a.k + b.k) * 0.5) * 2.2)
                    ctx.beginPath()
                    ctx.moveTo(a.x, a.y)
                    ctx.lineTo(b.x, b.y)
                    ctx.stroke()
                }
                // Glowing vertices
                for (var v = 0; v < pCube.length; v++) {
                    ctx.fillStyle = fg.toString()
                    ctx.beginPath()
                    ctx.arc(pCube[v].x, pCube[v].y, Math.max(2.0, 3.2 * pCube[v].k), 0, Math.PI * 2)
                    ctx.fill()
                }

                // 2. Inner counter-rotating octahedron (radius 82)
                var Ri = 80.0 * unit
                var octVerts = [
                    [0, -Ri, 0], [0, Ri, 0],
                    [-Ri, 0, 0], [Ri, 0, 0],
                    [0, 0, -Ri], [0, 0, Ri]
                ]
                var octEdges = [
                    [0,2],[0,3],[0,4],[0,5],
                    [1,2],[1,3],[1,4],[1,5],
                    [2,4],[4,3],[3,5],[5,2]
                ]
                var pOct = []
                var invA = -win.animTime * 0.9
                for (var o = 0; o < octVerts.length; o++) {
                    var ox0 = octVerts[o][0], oy0 = octVerts[o][1], oz0 = octVerts[o][2]
                    var ox1 = ox0 * Math.cos(invA) - oz0 * Math.sin(invA)
                    var oz1 = ox0 * Math.sin(invA) + oz0 * Math.cos(invA)
                    pOct.push(project3D(ox1, oy0, oz1))
                }
                for (var oe = 0; oe < octEdges.length; oe++) {
                    var oa = pOct[octEdges[oe][0]]
                    var ob = pOct[octEdges[oe][1]]
                    ctx.strokeStyle = "#f59e0b"
                    ctx.lineWidth = 2.0
                    ctx.beginPath()
                    ctx.moveTo(oa.x, oa.y)
                    ctx.lineTo(ob.x, ob.y)
                    ctx.stroke()
                }

                // 3. Orbiting equatorial 3D ring
                var ringR = 205.0 * unit
                var segs = 48
                ctx.beginPath()
                for (var s = 0; s <= segs; s++) {
                    var th = (s / segs) * Math.PI * 2
                    var pt = project3D(Math.cos(th) * ringR, Math.sin(th * 2) * 18 * unit, Math.sin(th) * ringR)
                    if (s === 0) ctx.moveTo(pt.x, pt.y)
                    else ctx.lineTo(pt.x, pt.y)
                }
                ctx.strokeStyle = Qt.rgba(cyan.r, cyan.g, cyan.b, 0.72).toString()
                ctx.lineWidth = 1.6
                ctx.stroke()

                // Title badge floating near top
                var shT = win.eyeShiftLogical(8.0, eyeSign)
                ctx.fillStyle = accent.toString()
                ctx.font = "bold " + Math.max(12, Math.round(14 * unit)) + "px monospace"
                ctx.fillText("SCENE 2 · TRUE DUAL-CAMERA 3D HOLOGRAM  (head-tracked + binocular)", eyeX + Math.round(32 * unit) + shT, Math.round(38 * unit))
            }

            // =================================================================
            // SCENE 3: TEXT SHARPNESS & OPTICAL CALIBRATION CHART
            // =================================================================
            function drawSceneCalibration(ctx, eyeX, eyeW, eyeH, eyeSign) {
                var accent = parallax.accentColor
                var cyan = parallax.cyanColor
                var fg = parallax.fgColor
                var unit = eyeH / 864.0
                var pad = Math.round(34 * unit)

                // Left column: Monospace font sharpness test (zero disparity focal plane)
                ctx.fillStyle = "rgba(6, 10, 14, 0.92)"
                drawRoundedRect(ctx, eyeX + pad, pad, Math.round(eyeW * 0.54), eyeH - pad * 2 - Math.round(80 * unit), 10)
                ctx.fill()
                ctx.strokeStyle = "rgba(148, 163, 184, 0.4)"
                ctx.lineWidth = 1.2
                ctx.stroke()

                ctx.fillStyle = accent.toString()
                ctx.font = "bold " + Math.max(11, Math.round(13 * unit)) + "px monospace"
                ctx.fillText("1080p FULL-SBS TEXT SHARPNESS TEST (Z = 0px)", eyeX + pad + 16, pad + Math.round(28 * unit))

                var sizes = [9, 10, 11, 12, 13, 15, 18]
                var yCursor = pad + Math.round(62 * unit)
                for (var i = 0; i < sizes.length; i++) {
                    var sz = sizes[i]
                    ctx.fillStyle = "#94a3b8"
                    ctx.font = "bold 11px monospace"
                    ctx.fillText(sz + "px", eyeX + pad + 16, yCursor)
                    ctx.fillStyle = fg.toString()
                    ctx.font = sz + "px monospace"
                    ctx.fillText("fn stereo_shift(x: f32) -> i32 { 0O1lI != [a+b] }", eyeX + pad + 62, yCursor)
                    yCursor += Math.round((sz + 24) * unit)
                }

                // Vernier stereo alignment crosshair (Left draws vertical + top label, Right draws horizontal)
                var vx = eyeX + pad + Math.round(eyeW * 0.27)
                var vy = yCursor + Math.round(58 * unit)
                ctx.strokeStyle = "#f59e0b"
                ctx.lineWidth = 1.5
                ctx.beginPath()
                ctx.arc(vx, vy, 26, 0, Math.PI * 2)
                ctx.stroke()
                ctx.beginPath()
                if (eyeSign > 0) {
                    ctx.moveTo(vx, vy - 38); ctx.lineTo(vx, vy + 38)
                } else {
                    ctx.moveTo(vx - 38, vy); ctx.lineTo(vx + 38, vy)
                }
                ctx.stroke()
                ctx.fillStyle = "#f59e0b"
                ctx.font = "11px monospace"
                ctx.fillText("Vernier fusion check: should form a clean '+' inside circle", eyeX + pad + 16, vy + 54)

                // Right column: 5 stacked depth disparity cards side-by-side vertically
                var steps = [
                    { label: "RECESSED",  disp: -6, col: "#94a3b8" },
                    { label: "FOCAL 4m",  disp:  0, col: "#a78bfa" },
                    { label: "SUBTLE",    disp:  4, col: accent.toString() },
                    { label: "COMFORT",   disp:  8, col: cyan.toString() },
                    { label: "DEEP POP",  disp: 14, col: "#f59e0b" }
                ]
                var rxBase = eyeX + pad + Math.round(eyeW * 0.58)
                var rw = Math.round(eyeW * 0.34)
                var rh = Math.round(86 * unit)
                for (var s = 0; s < steps.length; s++) {
                    var st = steps[s]
                    var sh = win.eyeShiftLogical(st.disp, eyeSign)
                    var sy = pad + s * Math.round(108 * unit)
                    ctx.fillStyle = "rgba(8, 12, 18, 0.94)"
                    drawRoundedRect(ctx, rxBase + sh, sy, rw, rh, 10)
                    ctx.fill()
                    ctx.strokeStyle = st.col
                    ctx.lineWidth = 2.0
                    ctx.stroke()

                    ctx.fillStyle = st.col
                    ctx.font = "bold " + Math.max(11, Math.round(13 * unit)) + "px monospace"
                    ctx.fillText(st.label + "  [" + win.fmtSigned(st.disp * win.effectiveGain) + "]", rxBase + sh + 14, sy + Math.round(32 * unit))
                    ctx.fillStyle = fg.toString()
                    ctx.font = Math.max(10, Math.round(11 * unit)) + "px monospace"
                    var deg = (Math.abs(st.disp * win.effectiveGain) / 41.74).toFixed(2)
                    ctx.fillText("Angular disparity: " + deg + " deg", rxBase + sh + 14, sy + Math.round(58 * unit))
                }
            }

            // =================================================================
            // SHARED FLOATING BOTTOM HUD (Z3: +10 px)
            // =================================================================
            function drawBottomHud(ctx, eyeX, eyeW, eyeH, eyeSign) {
                var accent = parallax.accentColor
                var fg = parallax.fgColor
                var unit = eyeH / 864.0
                var pad = Math.round(28 * unit)
                var hudH = Math.round(64 * unit)
                var sh = win.eyeShiftLogical(10.0, eyeSign)
                var hx = eyeX + pad + sh
                var hy = eyeH - hudH - Math.round(16 * unit)
                var hw = eyeW - pad * 2

                ctx.fillStyle = "rgba(5, 9, 14, 0.94)"
                drawRoundedRect(ctx, hx, hy, hw, hudH, 10)
                ctx.fill()
                ctx.strokeStyle = Qt.rgba(accent.r, accent.g, accent.b, 0.65).toString()
                ctx.lineWidth = 1.5
                ctx.stroke()

                var bgName = win.bgMode === 0 ? "Cyber" : (win.bgMode === 1 ? "Stars" : "AR-Black")
                var tStr = win.secondsLeft > 0 ? ("Auto-exit " + win.secondsLeft + "s [T hold]") : "Auto-exit OFF"

                ctx.fillStyle = accent.toString()
                ctx.font = "bold " + Math.max(10, Math.round(12 * unit)) + "px monospace"
                ctx.fillText(
                    "[1] Desktop Z-Stack   [2] 3D Hologram   [3] Text & Calibration   [G] BG:" + bgName,
                    hx + 16, hy + Math.round(25 * unit)
                )
                ctx.fillStyle = fg.toString()
                ctx.font = Math.max(10, Math.round(11 * unit)) + "px monospace"
                ctx.fillText(
                    "[Up/Down] Gain " + win.depthGain.toFixed(2) + "x   [Space] 2D/3D A/B   [Esc/Q] Exit & Revert 2D   |   " + tStr,
                    hx + 16, hy + Math.round(48 * unit)
                )
            }

            function drawEyeFull(ctx, eyeX, eyeW, eyeH, eyeSign) {
                ctx.save()
                ctx.beginPath()
                ctx.rect(eyeX, 0, eyeW, eyeH)
                ctx.clip()

                drawBackgroundEye(ctx, eyeX, eyeW, eyeH, eyeSign)

                if (win.sceneMode === 1) {
                    drawSceneDesktop(ctx, eyeX, eyeW, eyeH, eyeSign)
                } else if (win.sceneMode === 2) {
                    drawSceneHologram(ctx, eyeX, eyeW, eyeH, eyeSign)
                } else {
                    drawSceneCalibration(ctx, eyeX, eyeW, eyeH, eyeSign)
                }

                drawBottomHud(ctx, eyeX, eyeW, eyeH, eyeSign)
                ctx.restore()
            }

            onPaint: {
                var ctx = getContext("2d")
                ctx.fillStyle = "#000000"
                ctx.fillRect(0, 0, width, height)

                var halfW = Math.floor(width * 0.5)
                // LEFT EYE [0 .. halfW) -> eyeSign = +1
                drawEyeFull(ctx, 0, halfW, height, +1)
                // RIGHT EYE [halfW .. width) -> eyeSign = -1
                drawEyeFull(ctx, halfW, width - halfW, height, -1)

                if (previewMode) {
                    ctx.strokeStyle = "rgba(255,255,255,0.28)"
                    ctx.lineWidth = 1
                    ctx.beginPath()
                    ctx.moveTo(halfW, 0)
                    ctx.lineTo(halfW, height)
                    ctx.stroke()
                }
            }
        }
    }
}
