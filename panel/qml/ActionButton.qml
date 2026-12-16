import QtQuick

Rectangle {
    id: root
    property string text: ""
    property bool primary: false
    property bool danger: false
    property bool compact: false
    property bool interactive: true
    signal clicked()

    implicitWidth: label.implicitWidth + (compact ? 18 : 24)
    implicitHeight: compact ? 28 : 32
    radius: 7
    opacity: interactive ? 1.0 : 0.45

    color: {
        if (primary) return ma.pressed ? Qt.darker(backend.accent, 1.15) : (ma.containsMouse ? Qt.lighter(backend.accent, 1.08) : backend.accent)
        if (danger) return ma.containsMouse ? Qt.rgba(backend.red.r, backend.red.g, backend.red.b, 0.22) : backend.bg
        return ma.pressed ? backend.border : (ma.containsMouse ? backend.surfaceAlt : backend.bg)
    }
    border.width: 1
    border.color: primary ? backend.accent : (danger && ma.containsMouse ? backend.red : backend.border)

    Behavior on color { ColorAnimation { duration: 100 } }

    Text {
        id: label
        anchors.centerIn: parent
        text: root.text
        color: primary ? backend.bgDark : (danger && ma.containsMouse ? backend.red : backend.fg)
        font.pixelSize: compact ? 11 : 12
        font.bold: primary
    }

    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        enabled: root.interactive
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.clicked()
    }
}
