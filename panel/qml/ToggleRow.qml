import QtQuick
import QtQuick.Layouts

Item {
    id: root
    property string label: ""
    property string description: ""
    property bool checked: false
    property bool interactive: true
    signal toggled(bool nextValue)

    Layout.fillWidth: true
    implicitHeight: Math.max(32, row.implicitHeight)
    opacity: interactive ? 1.0 : 0.45

    RowLayout {
        id: row
        anchors.fill: parent
        spacing: 12

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text {
                text: root.label
                color: backend.fg
                font.pixelSize: 13
                font.weight: Font.Medium
                elide: Text.ElideRight
                Layout.fillWidth: true
            }
            Text {
                visible: root.description !== ""
                text: root.description
                color: backend.fgMuted
                font.pixelSize: 11
                wrapMode: Text.WordWrap
                Layout.fillWidth: true
            }
        }

        Rectangle {
            id: track
            Layout.alignment: Qt.AlignVCenter
            implicitWidth: 40
            implicitHeight: 22
            radius: 11
            color: root.checked ? backend.accent : backend.bg
            border.width: 1
            border.color: root.checked ? backend.accent : backend.border

            Behavior on color { ColorAnimation { duration: 130 } }

            Rectangle {
                width: 16
                height: 16
                radius: 8
                y: 3
                x: root.checked ? parent.width - width - 3 : 3
                color: root.checked ? backend.bgDark : backend.fgMuted

                Behavior on x { NumberAnimation { duration: 130; easing.type: Easing.OutCubic } }
            }
        }
    }

    MouseArea {
        anchors.fill: parent
        enabled: root.interactive
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: root.toggled(!root.checked)
    }
}
