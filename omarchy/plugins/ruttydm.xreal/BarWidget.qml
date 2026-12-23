import QtQuick
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import qs.Commons
import qs.Commons as Commons
import qs.Ui

// XREAL glasses bar panel. Hidden until the glasses are plugged in.
// Preserves all automatic display hooks (`xreal connected|disconnected|reapply`),
// subscribes to live worn state via `xreal-sense`, exposes quick optics, spatial
// screen, profile switching, and display controls, and launches `xreal-panel`
// for full settings, profile creation, and live telemetry.
Panel {
  id: root
  moduleName: "ruttydm.xreal"
  ipcTarget: "ruttydm.xreal"

  property var info: ({ connected: false })
  property var hw: ({ connected: false })
  property bool parallaxEnabled: false
  property var profileList: []
  property string activeProfile: ""
  property bool known: false      // first status read done

  readonly property bool connected: info.connected === true
  readonly property bool hwConnected: hw.connected === true
  readonly property var rates: info.rates || []
  readonly property int maxRate: rates.length > 0 ? rates[0] : 0
  readonly property string ratePref: info.ratePref || "max"
  readonly property bool prefUnavailable: ratePref !== "max" && rates.indexOf(parseInt(ratePref)) < 0
  readonly property string wornState: info.worn || "unknown"
  readonly property bool wornKnown: wornState === "worn" || wornState === "not_worn"
  readonly property bool isWorn: wornState === "worn"
  readonly property string wornLabel: wornState === "worn"
    ? strings.t("worn.on")
    : (wornState === "not_worn" ? strings.t("worn.off") : "")

  readonly property int hwBrightness: typeof hw.brightness === "number" ? hw.brightness : 9
  readonly property int hwBrightnessMax: typeof hw.brightness_levels === "number" ? Math.max(1, hw.brightness_levels - 1) : 9
  readonly property string hwDimmer: typeof hw.dimmer === "string" ? hw.dimmer : ""
  readonly property bool hwUltraWide: hw.ultrawide === true
  readonly property bool hwStabilizer: hw.stabilizer === true
  // Null on firmware that doesn't answer the size / distance commands.
  readonly property bool hwScreenAdjustable: typeof hw.screen_size_pct === "number" && typeof hw.screen_distance_m === "number"

  readonly property color fg: Commons.Color.popups.text
  readonly property color dim: Qt.darker(fg, 1.45)
  readonly property color accent: Commons.Color.accent

  visible: connected
  implicitWidth: connected ? button.implicitWidth : 0
  implicitHeight: button.implicitHeight

  function refresh() {
    if (statusProc.running) statusProc.again = true
    else statusProc.running = true
  }

  function refreshGlasses() {
    if (glassesProc.running) glassesProc.again = true
    else glassesProc.running = true
  }

  function refreshProfiles() {
    if (profilesProc.running) profilesProc.again = true
    else profilesProc.running = true
  }

  function refreshOpenData() {
    refresh()
    refreshGlasses()
    refreshProfiles()
    refreshSenseCfg()
  }

  function refreshSenseCfg() {
    if (senseCfgProc.running) senseCfgProc.again = true
    else senseCfgProc.running = true
  }

  function run(args) {
    actionProc.queue.push(["xreal"].concat(args))
    if (!actionProc.running) actionProc.next()
  }

  function runSense(args, refreshAfter) {
    senseCmdProc.queue.push({ cmd: ["xreal-sense"].concat(args), refreshAfter: refreshAfter || "glasses" })
    if (!senseCmdProc.running) senseCmdProc.next()
  }

  function setHw(setting, val) {
    var patch = {}
    if (setting === "brightness") patch.brightness = Number(val)
    else if (setting === "dimmer") patch.dimmer = String(val)
    else if (setting === "ultrawide") patch.ultrawide = (val === "on" || val === true)
    else if (setting === "stabilizer") patch.stabilizer = (val === "on" || val === true)
    else if (setting === "size") patch.screen_size_pct = Number(val)
    else if (setting === "distance") patch.screen_distance_m = Number(val)
    optimisticHw(patch)
    var refreshAfter = "glasses"
    if (setting === "ultrawide") refreshAfter = "all"
    else if (setting === "size" || setting === "distance") refreshAfter = "screen"
    runSense(["glasses", "set", setting, String(val)], refreshAfter)
  }

  function applyProfile(id) {
    root.activeProfile = id
    runSense(["profile", "apply", id], "all")
  }

  function openControlPanel(tab) {
    var cmd = tab ? ["xreal-panel", "--tab", tab] : ["xreal-panel"]
    Quickshell.execDetached(cmd)
    root.close()
  }

  // Show a choice at once; the next status read confirms it.
  function optimistic(patch) {
    var next = {}
    for (var k in root.info) next[k] = root.info[k]
    for (var p in patch) next[p] = patch[p]
    root.info = next
  }

  function optimisticHw(patch) {
    var next = {}
    for (var k in root.hw) next[k] = root.hw[k]
    for (var p in patch) next[p] = patch[p]
    root.hw = next
  }

  function applyStatus(raw) {
    var parsed
    try { parsed = JSON.parse(raw) } catch (e) { return }
    if (!parsed || typeof parsed !== "object") return
    var prev = root.info
    var first = !root.known
    root.info = parsed
    root.known = true
    if (first) return
    var was = prev.connected === true
    var locked = parsed.locked === true
    var usb = parsed.usb === true
    if (!was && parsed.connected === true) {
      if (!locked) run(["connected"])
    } else if (was && parsed.connected !== true) {
      root.close()
      // On Asahi apple-dcp, DPMS sleep while locked drops DP HPD while USB 3318 remains attached.
      if (!locked || !usb) run(["disconnected"])
    } else if (was && !locked && (prev.width !== parsed.width || prev.height !== parsed.height)) {
      run(["reapply"])
    }
  }

  function applyGlassesStatus(raw) {
    var parsed
    try { parsed = JSON.parse(raw) } catch (e) { return }
    if (!parsed || typeof parsed !== "object") return
    root.hw = parsed
  }

  function applySenseCfg(raw) {
    var parsed
    try { parsed = JSON.parse(raw) } catch (e) { return }
    if (!parsed || typeof parsed !== "object") return
    root.parallaxEnabled = !!(parsed.parallax && parsed.parallax.enabled === true)
  }

  function applyProfiles(raw) {
    var parsed
    try { parsed = JSON.parse(raw) } catch (e) { return }
    if (!parsed || typeof parsed !== "object") return
    root.activeProfile = typeof parsed.active === "string" ? parsed.active : ""
    var map = parsed.profiles || {}
    var arr = []
    for (var id in map) {
      if (Object.prototype.hasOwnProperty.call(map, id)) {
        var entry = map[id]
        arr.push({ id: id, name: (entry && entry.name) ? entry.name : id })
      }
    }
    root.profileList = arr
  }

  function fmtScale(s) { return Commons.I18n.formatNumber(s, s === 1 ? 0 : 2) }

  Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  onOpenedChanged: {
    if (opened) {
      if (!root.connected) {
        root.close()
        return
      }
      root.refreshOpenData()
    }
  }

  Component.onCompleted: refresh()

  // Monitors come and go (and the laptop screen turns off/on): re-read.
  readonly property int monitorCount: Hyprland.monitors.values.length
  onMonitorCountChanged: debounce.restart()

  Timer {
    id: debounce
    interval: 600
    onTriggered: {
      root.refresh()
      if (root.opened) root.refreshGlasses()
    }
  }

  // A mode change from the glasses' own menu re-plugs DisplayPort, which the monitor-count
  // hook above already catches, and worn state is pushed by senseWatchProc. So this poll is
  // only a safety net: slow while closed, quicker while the panel is open.
  Timer {
    interval: root.opened ? 3000 : 30000
    running: root.connected
    repeat: true
    onTriggered: root.refresh()
  }

  Process {
    id: statusProc
    property bool again: false
    command: ["xreal", "status"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyStatus(text)
    }
    onExited: if (again) { again = false; running = true }
  }

  Process {
    id: glassesProc
    property bool again: false
    command: ["xreal-sense", "glasses", "status"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyGlassesStatus(text)
    }
    onExited: if (again) { again = false; running = true }
  }

  Process {
    id: senseCfgProc
    property bool again: false
    command: ["xreal-sense", "config", "get", "--json"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applySenseCfg(text)
    }
    onExited: if (again) { again = false; running = true }
  }

  Process {
    id: profilesProc
    property bool again: false
    command: ["xreal-sense", "profile", "list", "--json"]
    stdout: StdioCollector {
      waitForEnd: true
      onStreamFinished: root.applyProfiles(text)
    }
    onExited: if (again) { again = false; running = true }
  }

  Process {
    id: actionProc
    property var queue: []
    function next() {
      if (queue.length === 0) { root.refresh(); return }
      command = queue.shift()
      running = true
    }
    onExited: next()
  }

  Process {
    id: senseCmdProc
    property var queue: []
    property string lastRefresh: "glasses"
    function next() {
      if (queue.length === 0) {
        if (lastRefresh === "all") {
          root.refreshOpenData()
          // Ultrawide / 3D / profile switches re-plug DisplayPort for ~2 s: read again after.
          replugRefresh.restart()
        }
        else if (lastRefresh === "cfg") root.refreshSenseCfg()
        else if (lastRefresh === "screen") screenRefresh.restart()
        else root.refreshGlasses()
        return
      }
      var item = queue.shift()
      lastRefresh = item.refreshAfter
      command = item.cmd
      running = true
    }
    onExited: next()
  }

  Timer {
    id: replugRefresh
    interval: 2800
    onTriggered: root.refreshOpenData()
  }

  // The glasses animate size / distance for 500 ms, and in 2D a new distance also changes
  // the size: read both once they have settled.
  Timer {
    id: screenRefresh
    interval: 700
    onTriggered: root.refreshGlasses()
  }

  // Restart the event watcher if it exits while the glasses are still connected
  // (e.g. `xreal-sense.service` restarted), otherwise live worn updates stop for good.
  Timer {
    id: watchRetry
    interval: 1500
    onTriggered: if (root.connected && !senseWatchProc.running) senseWatchProc.running = true
  }

  // Subscribe to xreal-sense discrete events while connected so worn state
  // updates immediately in the panel and tooltip instead of waiting for a poll.
  Process {
    id: senseWatchProc
    running: root.connected
    command: ["xreal-sense", "watch", "--events-only"]
    onExited: if (root.connected) watchRetry.restart()
    stdout: SplitParser {
      onRead: function(line) {
        var msg
        try { msg = JSON.parse(line) } catch (e) { return }
        if (!msg || typeof msg !== "object") return
        if (msg.type === "event" && msg.event === "worn_changed" && typeof msg.worn === "string") {
          root.optimistic({ worn: msg.worn })
          root.refresh()
        } else if (msg.type === "state" && msg.worn && typeof msg.worn.state === "string") {
          root.optimistic({ worn: msg.worn.state })
        }
      }
    }
  }

  BarIconButton {
    id: button
    anchors.fill: parent
    bar: root.bar
    text: "\u{F02AA}"
    active: root.opened
    tooltipText: root.connected && !root.opened
      ? strings.t("tooltip").arg(root.info.aspect || "").arg(root.info.refresh).arg(root.fmtScale(root.info.scale))
          + (root.wornKnown ? " · " + root.wornLabel : "")
          + "\n" + strings.t("rightClick")
      : ""
    onPressed: function(b) {
      if (b === Qt.RightButton) {
        root.optimistic({ laptop: root.info.laptop === "on" ? "off" : "on" })
        root.run(["laptop", "toggle"])
      } else {
        root.toggle()
      }
    }
  }

  component Caption: Text {
    textFormat: Text.PlainText
    width: parent ? parent.width : implicitWidth
    wrapMode: Text.Wrap
    color: root.dim
    font.family: Style.font.family
    font.pixelSize: Style.font.caption
  }

  // A label and its live value above a slider that applies on release.
  component ValueSlider: Column {
    id: valueSlider
    property string label: ""
    property string valueText: ""
    property alias minimum: slider.minimum
    property alias maximum: slider.maximum
    property alias step: slider.step
    property alias value: slider.value
    readonly property alias liveValue: slider.liveValue
    signal released(int value)

    width: parent ? parent.width : implicitWidth
    spacing: Style.space(4)

    RowLayout {
      width: parent.width
      Text {
        textFormat: Text.PlainText
        text: valueSlider.label
        color: root.fg
        font.family: Style.font.family
        font.pixelSize: Style.font.body
      }
      Item { Layout.fillWidth: true }
      Text {
        textFormat: Text.PlainText
        text: valueSlider.valueText
        color: root.dim
        font.family: Style.font.family
        font.pixelSize: Style.font.caption
      }
    }

    PanelSlider {
      id: slider
      width: parent.width
      bar: root.bar
      integer: true
      onReleased: function(v) { valueSlider.released(Math.round(v)) }
    }
  }

  KeyboardPanel {
    id: panel
    anchorItem: button
    owner: root
    bar: root.bar
    open: root.opened && root.connected
    focusTarget: panel.loadedContent
    contentWidth: panel.fittedContentWidth(Style.space(356))
    contentHeight: panel.fittedContentHeight(panel.loadedContentHeight)

    content: PanelKeyCatcher {
      anchors.fill: parent
      implicitHeight: column.implicitHeight
      onCloseRequested: root.close()
      onTabRequested: function(direction) { root.switchPanel(direction) }

      Flickable {
        anchors.fill: parent
        contentWidth: width
        contentHeight: column.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height

        Column {
          id: column
          width: parent.width
          spacing: Style.space(12)

          // ---- Header: glyph, model, worn pill, Control Panel launch --------
          Row {
            width: parent.width
            spacing: Style.space(10)

            Rectangle {
              id: badge
              width: Style.space(40)
              height: width
              radius: Style.cornerRadius > 0 ? width / 4 : 0
              color: Qt.rgba(root.accent.r, root.accent.g, root.accent.b, 0.15)
              Text {
                anchors.centerIn: parent
                textFormat: Text.PlainText
                text: "\u{F02AA}"
                color: root.accent
                font.family: Style.font.family
                font.pixelSize: Style.font.title || Style.font.subtitle * 1.4
              }
            }

            Column {
              width: parent.width - badge.width - gearBtn.width - parent.spacing * 2
              anchors.verticalCenter: parent.verticalCenter
              spacing: Style.space(2)

              Row {
                width: parent.width
                spacing: Style.space(6)
                Text {
                  textFormat: Text.PlainText
                  width: Math.min(implicitWidth, parent.width - (wornPill.visible ? wornPill.width + parent.spacing : 0))
                  anchors.verticalCenter: parent.verticalCenter
                  elide: Text.ElideRight
                  text: root.info.model || "XREAL"
                  color: root.fg
                  font.family: Style.font.family
                  font.pixelSize: Style.font.subtitle
                  font.bold: true
                }
                Rectangle {
                  id: wornPill
                  visible: root.wornKnown
                  anchors.verticalCenter: parent.verticalCenter
                  implicitWidth: wornRow.implicitWidth + Style.space(10)
                  implicitHeight: wornRow.implicitHeight + Style.space(4)
                  width: implicitWidth
                  height: implicitHeight
                  radius: height / 2
                  color: root.isWorn
                    ? Qt.rgba(root.accent.r, root.accent.g, root.accent.b, 0.18)
                    : Qt.rgba(root.fg.r, root.fg.g, root.fg.b, 0.10)
                  Row {
                    id: wornRow
                    anchors.centerIn: parent
                    spacing: Style.space(4)
                    Rectangle {
                      width: Style.space(6)
                      height: width
                      radius: width / 2
                      anchors.verticalCenter: parent.verticalCenter
                      color: root.isWorn ? root.accent : root.dim
                    }
                    Text {
                      textFormat: Text.PlainText
                      text: root.wornLabel
                      color: root.isWorn ? root.accent : root.dim
                      font.family: Style.font.family
                      font.pixelSize: Style.font.caption
                      font.bold: root.isWorn
                    }
                  }
                }
              }

              Text {
                textFormat: Text.PlainText
                text: strings.t("mode").arg(root.info.aspect || "").arg(root.info.width).arg(root.info.height).arg(root.info.refresh)
                color: root.fg
                font.family: Style.font.family
                font.pixelSize: Style.font.body
              }
              Caption { text: strings.t("feelsLike").arg(String(root.info.logical || "").replace("x", "×")) }
            }

            Button {
              id: gearBtn
              anchors.verticalCenter: parent.verticalCenter
              text: "\u{F0493}"
              tooltipText: strings.t("panel.open")
              foreground: root.fg
              fontFamily: Style.font.family
              fontSize: Style.font.subtitle
              bordered: true
              horizontalPadding: Style.space(8)
              verticalPadding: Style.space(6)
              onClicked: root.openControlPanel("")
            }
          }

          // ---- Profiles quick switcher --------------------------------------
          PanelSeparator {
            visible: root.profileList.length > 0
            foreground: root.fg
          }

          Column {
            visible: root.profileList.length > 0
            width: parent.width
            spacing: Style.space(6)

            RowLayout {
              width: parent.width
              PanelSectionHeader {
                text: strings.t("section.profiles")
                foreground: root.fg
                Layout.alignment: Qt.AlignVCenter
              }
              Item { Layout.fillWidth: true }
              Button {
                text: strings.t("profiles.manage")
                foreground: root.fg
                fontFamily: Style.font.family
                fontSize: Style.font.caption
                bordered: false
                horizontalPadding: Style.space(6)
                verticalPadding: Style.space(2)
                onClicked: root.openControlPanel("profiles")
              }
            }

            Flow {
              width: parent.width
              spacing: Style.space(6)

              Repeater {
                model: root.profileList
                delegate: Button {
                  required property var modelData
                  text: modelData.name
                  foreground: root.fg
                  fontFamily: Style.font.family
                  fontSize: Style.font.caption
                  bordered: true
                  selected: modelData.id === root.activeProfile
                  horizontalPadding: Style.space(10)
                  verticalPadding: Style.space(4)
                  onClicked: root.applyProfile(modelData.id)
                }
              }
            }
          }

          // ---- Optics (Brightness + Electrochromic Dimming) -----------------
          PanelSeparator {
            visible: root.hwConnected
            foreground: root.fg
          }

          Column {
            visible: root.hwConnected
            width: parent.width
            spacing: Style.space(8)

            PanelSectionHeader { text: strings.t("section.optics"); foreground: root.fg }

            RowLayout {
              width: parent.width
              Text {
                textFormat: Text.PlainText
                text: strings.t("brightness")
                color: root.fg
                font.family: Style.font.family
                font.pixelSize: Style.font.body
              }
              Item { Layout.fillWidth: true }
              Text {
                textFormat: Text.PlainText
                text: Math.round(brightnessSlider.value) + " / " + root.hwBrightnessMax
                color: root.dim
                font.family: Style.font.family
                font.pixelSize: Style.font.caption
              }
            }

            PanelSlider {
              id: brightnessSlider
              width: parent.width
              bar: root.bar
              minimum: 0
              maximum: root.hwBrightnessMax
              step: 1
              integer: true
              value: root.hwBrightness
              onReleased: function(v) { root.setHw("brightness", Math.round(v)) }
            }

            Text {
              textFormat: Text.PlainText
              text: strings.t("dimmer")
              color: root.dim
              font.family: Style.font.family
              font.pixelSize: Style.font.caption
            }

            ButtonGroup {
              foreground: root.fg
              accent: root.accent
              background: Commons.Color.popups.background
              focusable: false
              options: [
                { value: "clear", label: strings.t("dimmer.clear") },
                { value: "shade", label: strings.t("dimmer.shade") },
                { value: "theater", label: strings.t("dimmer.theater") }
              ]
              value: root.hwDimmer
              onChanged: function(v) { root.setHw("dimmer", v) }
            }
          }

          // ---- Spatial Screen (UltraWide, Stabilizer, Recenter) -------------
          PanelSeparator {
            visible: root.hwConnected
            foreground: root.fg
          }

          Column {
            visible: root.hwConnected
            width: parent.width
            spacing: Style.space(6)

            RowLayout {
              width: parent.width
              PanelSectionHeader {
                text: strings.t("section.spatial")
                foreground: root.fg
                Layout.alignment: Qt.AlignVCenter
              }
              Item { Layout.fillWidth: true }
              Button {
                text: strings.t("recenter")
                foreground: root.fg
                fontFamily: Style.font.family
                fontSize: Style.font.caption
                bordered: true
                horizontalPadding: Style.space(8)
                verticalPadding: Style.space(3)
                onClicked: root.runSense(["glasses", "recenter"], "glasses")
              }
            }

            ValueSlider {
              visible: root.hwScreenAdjustable
              label: strings.t("size")
              valueText: strings.t("size.value").arg(Commons.I18n.formatNumber(Math.round(liveValue), 0))
              minimum: root.hw.screen_size_min_pct || 80
              maximum: root.hw.screen_size_max_pct || 130
              step: 5
              value: root.hw.screen_size_pct || 100
              onReleased: function(v) { root.setHw("size", v) }
            }

            // Whole decimetres, because the slider only snaps to integers.
            ValueSlider {
              visible: root.hwScreenAdjustable
              label: strings.t("distance")
              valueText: strings.t("distance.value").arg(Commons.I18n.formatNumber(Math.round(liveValue) / 10, 1))
              minimum: Math.round((root.hw.screen_distance_min_m || 1) * 10)
              maximum: Math.round((root.hw.screen_distance_max_m || 10) * 10)
              step: 5
              value: Math.round((root.hw.screen_distance_m || 4) * 10)
              onReleased: function(v) { root.setHw("distance", (v / 10).toFixed(1)) }
            }

            Toggle {
              width: parent.width
              label: strings.t("ultrawide")
              description: strings.t("ultrawide.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.hwUltraWide
              onClicked: root.setHw("ultrawide", checked ? "off" : "on")
            }

            Toggle {
              width: parent.width
              label: strings.t("stabilizer")
              description: strings.t("stabilizer.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.hwStabilizer
              onClicked: root.setHw("stabilizer", checked ? "off" : "on")
            }

            Toggle {
              width: parent.width
              label: strings.t("parallax")
              description: strings.t("parallax.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.parallaxEnabled
              onClicked: {
                var next = !root.parallaxEnabled
                root.parallaxEnabled = next
                root.runSense(["config", "set", "parallax.enabled", next ? "true" : "false"], "cfg")
              }
            }
          }

          PanelSeparator { foreground: root.fg }

          // ---- Screens -------------------------------------------------------
          Column {
            width: parent.width
            spacing: Style.space(6)
            PanelSectionHeader { text: strings.t("section.screens"); foreground: root.fg }
            Toggle {
              width: parent.width
              label: strings.t("laptop")
              description: strings.t("laptop.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.info.laptop === "on"
              onClicked: { root.optimistic({ laptop: checked ? "off" : "on" }); root.run(["laptop", "toggle"]) }
            }
            Toggle {
              width: parent.width
              label: strings.t("mirror")
              description: strings.t("mirror.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.info.mirror === "on"
              onClicked: { root.optimistic({ mirror: checked ? "off" : "on" }); root.run(["mirror", "toggle"]) }
            }
            Toggle {
              width: parent.width
              label: strings.t("auto")
              description: strings.t("auto.desc")
              foreground: root.fg
              accent: root.accent
              checked: root.info.auto === "on"
              onClicked: { root.optimistic({ auto: checked ? "off" : "on" }); root.run(["auto", "toggle"]) }
            }
          }

          PanelSeparator { foreground: root.fg }

          // ---- Scale ---------------------------------------------------------
          Column {
            width: parent.width
            spacing: Style.space(8)
            PanelSectionHeader { text: strings.t("section.scale"); foreground: root.fg }
            ButtonGroup {
              foreground: root.fg
              accent: root.accent
              background: Commons.Color.popups.background
              focusable: false
              options: [
                { value: "1", label: Commons.I18n.formatNumber(1, 0) },
                { value: "1.25", label: Commons.I18n.formatNumber(1.25, 2) },
                { value: "1.333", label: Commons.I18n.formatNumber(1.33, 2) },
                { value: "1.5", label: Commons.I18n.formatNumber(1.5, 1) }
              ]
              value: {
                var s = root.info.scale || 0
                var opts = ["1", "1.25", "1.333", "1.5"]
                for (var i = 0; i < opts.length; i++) if (Math.abs(s - parseFloat(opts[i])) < 0.01) return opts[i]
                return ""
              }
              onChanged: function(v) { root.optimistic({ scale: parseFloat(v) }); root.run(["scale", v]) }
            }
            Caption { text: strings.t("scale.hint") }
          }

          PanelSeparator { foreground: root.fg }

          // ---- Refresh rate --------------------------------------------------
          Column {
            width: parent.width
            spacing: Style.space(8)
            PanelSectionHeader { text: strings.t("section.refresh"); foreground: root.fg }
            ButtonGroup {
              foreground: root.fg
              accent: root.accent
              background: Commons.Color.popups.background
              focusable: false
              options: {
                var o = [{ value: "max", label: strings.t("rate.auto") }]
                for (var i = 0; i < root.rates.length; i++)
                  o.push({ value: String(root.rates[i]), label: strings.t("rate.hz").arg(root.rates[i]) })
                if (root.prefUnavailable)
                  o.push({ value: root.ratePref, label: strings.t("rate.hz").arg(root.ratePref) })
                return o
              }
              value: root.ratePref
              onChanged: function(v) { root.optimistic({ ratePref: v }); root.run(["rate", v]) }
            }
            Caption {
              text: root.prefUnavailable
                ? strings.t("rate.saved").arg(root.ratePref).arg(root.info.refresh)
                : (root.maxRate < 120 ? strings.t("rate.hint120") : strings.t("rate.hintAuto"))
            }
          }

          PanelSeparator { foreground: root.fg }

          // ---- Full Control Panel footer button ------------------------------
          Button {
            width: parent.width
            text: "\u{F0493}  " + strings.t("panel.button")
            foreground: root.fg
            fontFamily: Style.font.family
            fontSize: Style.font.body
            bordered: true
            horizontalPadding: Style.space(10)
            verticalPadding: Style.space(6)
            onClicked: root.openControlPanel("")
          }
        }
      }
    }
  }
}
