import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: root
    property string label: ""
    property string valueText: ""
    property string leftHint: ""
    property string centerHint: ""
    property string rightHint: ""
    property int minimum: 0
    property int maximum: 9
    property int value: 0
    property int tickEvery: 1
    property bool interactive: true
    signal committed(int nextValue)

    property int previewValue: value
    property bool dragging: false

    onValueChanged: {
        if (!dragging) previewValue = value
    }

    Layout.fillWidth: true
    spacing: 6
    opacity: interactive ? 1.0 : 0.45

    RowLayout {
        Layout.fillWidth: true
        Text {
            text: root.label
            color: backend.fg
            font.pixelSize: 13
            font.weight: Font.Medium
        }
        Item { Layout.fillWidth: true }
        Text {
            text: root.valueText !== "" ? root.valueText : (root.previewValue + " / " + root.maximum)
            color: backend.accent
            font.family: "JetBrainsMono Nerd Font"
            font.pixelSize: 12
            font.bold: true
        }
    }

    Item {
        id: trackArea
        Layout.fillWidth: true
        implicitHeight: 24

        readonly property real frac: (root.maximum > root.minimum)
            ? Math.max(0, Math.min(1, (root.previewValue - root.minimum) / (root.maximum - root.minimum)))
            : 0
        readonly property real pad: 8
        readonly property real usable: Math.max(1, width - pad * 2)

        Rectangle {
            id: groove
            x: trackArea.pad
            anchors.verticalCenter: parent.verticalCenter
            width: trackArea.usable
            height: 6
            radius: 3
            color: backend.bg
            border.width: 1
            border.color: backend.border

            Rectangle {
                width: Math.max(6, parent.width * trackArea.frac)
                height: parent.height
                radius: 3
                color: backend.accent
            }
        }

        // Step ticks
        Repeater {
            model: Math.max(0, Math.floor((root.maximum - root.minimum) / root.tickEvery) + 1)
            delegate: Rectangle {
                required property int index
                readonly property real t: (root.maximum > root.minimum) ? index * root.tickEvery / (root.maximum - root.minimum) : 0
                x: trackArea.pad + trackArea.usable * t - 1
                y: trackArea.height / 2 + 6
                width: 2
                height: 3
                radius: 1
                color: (root.minimum + index * root.tickEvery <= root.previewValue) ? backend.accent : backend.border
                opacity: 0.7
            }
        }

        // Handle knob
        Rectangle {
            id: knob
            width: 16
            height: 16
            radius: 8
            x: trackArea.pad + trackArea.usable * trackArea.frac - width / 2
            anchors.verticalCenter: parent.verticalCenter
            color: dragMa.pressed || dragMa.containsMouse ? backend.fg : backend.accent
            border.width: 2
            border.color: backend.bgDark
        }

        MouseArea {
            id: dragMa
            anchors.fill: parent
            hoverEnabled: true
            enabled: root.interactive
            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor

            function valueFromX(px) {
                var f = Math.max(0, Math.min(1, (px - trackArea.pad) / trackArea.usable))
                return Math.round(root.minimum + f * (root.maximum - root.minimum))
            }

            onPressed: function(ev) {
                root.dragging = true
                root.previewValue = valueFromX(ev.x)
            }
            onPositionChanged: function(ev) {
                if (pressed) root.previewValue = valueFromX(ev.x)
            }
            onReleased: {
                root.dragging = false
                root.committed(root.previewValue)
            }
        }
    }

    RowLayout {
        visible: root.leftHint !== "" || root.centerHint !== "" || root.rightHint !== ""
        Layout.fillWidth: true
        Text {
            text: root.leftHint
            color: backend.fgMuted
            font.pixelSize: 10
        }
        Item { Layout.fillWidth: true }
        Text {
            text: root.centerHint
            color: backend.fgMuted
            font.pixelSize: 10
        }
        Item { Layout.fillWidth: true }
        Text {
            text: root.rightHint
            color: backend.fgMuted
            font.pixelSize: 10
        }
    }
}
