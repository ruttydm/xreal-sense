import QtQuick
import QtQuick.Layouts

Rectangle {
    id: root
    property string title: ""
    property string subtitle: ""
    property alias headerExtra: headerExtraSlot.data
    default property alias body: bodyCol.data

    Layout.fillWidth: true
    implicitHeight: innerCol.implicitHeight + 28
    radius: 10
    color: backend.surface
    border.width: 1
    border.color: backend.border

    ColumnLayout {
        id: innerCol
        anchors {
            left: parent.left
            right: parent.right
            top: parent.top
            margins: 14
        }
        spacing: 10

        RowLayout {
            visible: root.title !== "" || headerExtraSlot.children.length > 0
            Layout.fillWidth: true
            spacing: 8

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    visible: root.title !== ""
                    Layout.fillWidth: true
                    text: root.title.toUpperCase()
                    color: backend.fgMuted
                    font.pixelSize: 11
                    font.bold: true
                    font.letterSpacing: 0.9
                }
                Text {
                    visible: root.subtitle !== ""
                    text: root.subtitle
                    color: backend.fgMuted
                    font.pixelSize: 11
                    wrapMode: Text.WordWrap
                    Layout.fillWidth: true
                }
            }

            Item {
                Layout.fillWidth: true
            }

            RowLayout {
                id: headerExtraSlot
                Layout.fillWidth: false
                Layout.alignment: Qt.AlignVCenter | Qt.AlignRight
                spacing: 6
            }
        }

        ColumnLayout {
            id: bodyCol
            Layout.fillWidth: true
            spacing: 10
        }
    }
}
