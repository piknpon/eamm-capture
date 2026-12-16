pragma Singleton
import QtQuick

QtObject {
    id: theme

    property color bgBase: "#1a1b26"
    property color bgSurface: "#24273a"
    property color bgElevated: "#313244"
    property color bgOverlay: "#181825"
    property color border: "#3b3e52"
    property color borderStrong: "#585b70"
    property color fgPrimary: "#cdd6f4"
    property color fgSecondary: "#bac2de"
    property color fgMuted: "#7f849c"
    property color fgOnAccent: "#11111b"
    property color accent: "#89b4fa"
    property color accentAlt: "#cba6f7"
    property color success: "#a6e3a1"
    property color warning: "#f9e2af"
    property color danger: "#f38ba8"

    property string fontFamily: "JetBrainsMono Nerd Font"
    property string mode: "dark"

    readonly property int fontSizeHeading: 12
    readonly property int fontSizeBody: 11
    readonly property int fontSizeTiny: 10
    readonly property int radiusSmall: 2
    readonly property int radiusPanel: 4
    readonly property int borderWidth: 1
    readonly property int animDuration: 110

    function applyPalette(p) {
        if (!p) return;
        if (p.bgBase) theme.bgBase = p.bgBase;
        if (p.bgSurface) theme.bgSurface = p.bgSurface;
        if (p.bgElevated) theme.bgElevated = p.bgElevated;
        if (p.bgOverlay) theme.bgOverlay = p.bgOverlay;
        if (p.border) theme.border = p.border;
        if (p.borderStrong) theme.borderStrong = p.borderStrong;
        if (p.fgPrimary) theme.fgPrimary = p.fgPrimary;
        if (p.fgSecondary) theme.fgSecondary = p.fgSecondary;
        if (p.fgMuted) theme.fgMuted = p.fgMuted;
        if (p.fgOnAccent) theme.fgOnAccent = p.fgOnAccent;
        if (p.accent) theme.accent = p.accent;
        if (p.accentAlt) theme.accentAlt = p.accentAlt;
        if (p.success) theme.success = p.success;
        if (p.warning) theme.warning = p.warning;
        if (p.danger) theme.danger = p.danger;
        if (p.fontFamily) theme.fontFamily = p.fontFamily;
        if (p.mode) theme.mode = p.mode;
    }
}
