import QtQuick
import QtQuick.Layouts

Rectangle {
    id: root
    // options: [{ value: "...", label: "..." }, ...]
    property var options: []
    property string value: ""
    property bool interactive: true
    signal selected(string nextValue)

    Layout.fillWidth: true
    implicitHeight: 32
    radius: 8
    color: backend.bg
    border.width: 1
    border.color: backend.border
    opacity: interactive ? 1.0 : 0.45

    RowLayout {
        anchors.fill: parent
        anchors.margins: 3
        spacing: 3

        Repeater {
            model: root.options
            delegate: Rectangle {
                required property var modelData
                readonly property bool isActive: String(modelData.value) === String(root.value)
                Layout.fillWidth: true
                Layout.fillHeight: true
                radius: 6
                color: isActive
                    ? backend.accent
                    : (ma.containsMouse && root.interactive ? backend.surfaceAlt : "transparent")

                Behavior on color { ColorAnimation { duration: 110 } }

                Text {
                    anchors.centerIn: parent
                    text: modelData.label
                    color: isActive ? backend.bgDark : backend.fg
                    font.pixelSize: 12
                    font.bold: isActive
                    elide: Text.ElideRight
                }

                MouseArea {
                    id: ma
                    anchors.fill: parent
                    hoverEnabled: true
                    enabled: root.interactive
                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                    onClicked: {
                        if (!isActive) root.selected(String(modelData.value))
                    }
                }
            }
        }
    }
}
