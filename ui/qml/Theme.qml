pragma Singleton
import QtQuick

QtObject {
    id: theme

    readonly property var palette: (typeof CaptureCtrl !== "undefined" && CaptureCtrl && CaptureCtrl.theme) ? CaptureCtrl.theme : ({})
    function pick(key, fallback) {
        return (palette && palette[key] !== undefined && palette[key] !== "") ? palette[key] : fallback;
    }

    readonly property color bgBase: pick("bgBase", "#1a1b26")
    readonly property color bgSurface: pick("bgSurface", "#24273a")
    readonly property color bgElevated: pick("bgElevated", "#313244")
    readonly property color bgOverlay: pick("bgOverlay", "#181825")
    readonly property color border: pick("border", "#3b3e52")
    readonly property color borderStrong: pick("borderStrong", "#585b70")
    readonly property color fgPrimary: pick("fgPrimary", "#cdd6f4")
    readonly property color fgSecondary: pick("fgSecondary", "#bac2de")
    readonly property color fgMuted: pick("fgMuted", "#7f849c")
    readonly property color fgOnAccent: pick("fgOnAccent", "#11111b")
    readonly property color accent: pick("accent", "#89b4fa")
    readonly property color accentAlt: pick("accentAlt", "#cba6f7")
    readonly property color success: pick("success", "#a6e3a1")
    readonly property color warning: pick("warning", "#f9e2af")
    readonly property color danger: pick("danger", "#f38ba8")

    readonly property string fontFamily: pick("fontFamily", "JetBrainsMono Nerd Font")
    readonly property int fontSizeHeading: 12
    readonly property int fontSizeBody: 11
    readonly property int fontSizeTiny: 10
    readonly property int radiusSmall: 2
    readonly property int radiusPanel: 4
    readonly property int borderWidth: 1
    readonly property int animDuration: 110
}
