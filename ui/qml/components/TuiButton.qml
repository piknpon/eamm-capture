import QtQuick
import EammCapture

Rectangle {
    id: btn

    property string label: ""
    property string icon: ""
    property bool active: false
    property bool primary: false
    property bool danger: false
    property int horizontalPadding: 8

    signal clicked()

    implicitHeight: 22
    implicitWidth: row.implicitWidth + horizontalPadding * 2
    radius: Theme.radiusSmall
    color: {
        if (primary) return mouse.containsMouse ? Qt.lighter(Theme.accent, 1.08) : Theme.accent;
        if (danger) return mouse.containsMouse ? Qt.rgba(Theme.danger.r, Theme.danger.g, Theme.danger.b, 0.25) : Qt.rgba(Theme.danger.r, Theme.danger.g, Theme.danger.b, 0.14);
        if (active) return Qt.rgba(Theme.accent.r, Theme.accent.g, Theme.accent.b, 0.18);
        return mouse.containsMouse ? Theme.bgElevated : Theme.bgSurface;
    }
    border.width: Theme.borderWidth
    border.color: {
        if (primary) return Theme.accent;
        if (danger) return Theme.danger;
        if (active) return Theme.accent;
        return mouse.containsMouse ? Theme.borderStrong : Theme.border;
    }

    Behavior on color { ColorAnimation { duration: Theme.animDuration } }

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 5

        Text {
            visible: btn.icon.length > 0
            text: btn.icon
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSizeBody
            color: btn.primary ? Theme.fgOnAccent : (btn.danger ? Theme.danger : (btn.active ? Theme.accent : Theme.fgSecondary))
        }

        Text {
            visible: btn.label.length > 0
            text: btn.label
            font.family: Theme.fontFamily
            font.pixelSize: Theme.fontSizeBody
            font.bold: btn.primary || btn.active
            color: btn.primary ? Theme.fgOnAccent : (btn.danger ? Theme.danger : (btn.active ? Theme.fgPrimary : Theme.fgSecondary))
        }
    }

    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: btn.clicked()
    }
}
