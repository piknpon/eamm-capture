import QtQuick
import QtQuick.Window
import EammCapture
import "components"

Window {
    id: win

    Component.onCompleted: {
        if (typeof CaptureCtrl !== "undefined" && CaptureCtrl) {
            Theme.applyPalette(CaptureCtrl.theme);
        }
    }

    Connections {
        target: CaptureCtrl
        function onThemeChanged() {
            Theme.applyPalette(CaptureCtrl.theme);
        }
    }

    property string outputName: ""
    property int outputX: 0
    property int outputY: 0
    property int outputW: 1920
    property int outputH: 1080
    property real outputScale: 1.0
    property bool isPrimary: true

    flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.BypassWindowManagerHint
    color: "#000000"
    title: "Eamm Capture — " + outputName

    // Logical selection coordinates relative to this output
    property bool dragging: false
    property bool hasSelection: false
    property real selX: 0
    property real selY: 0
    property real selW: 0
    property real selH: 0
    property real dragStartX: 0
    property real dragStartY: 0

    // Hovered window (window mode)
    property var outputWindows: CaptureCtrl ? CaptureCtrl.windowsForOutput(outputName, outputX, outputY, outputW, outputH) : []
    property var hoveredWindow: null

    // Convert logical overlay rect to physical pixel coordinates of the frozen frame
    function physicalRect() {
        const sx = frozenImg.sourceSize.width > 0 ? (frozenImg.sourceSize.width / Math.max(1, win.width)) : outputScale;
        const sy = frozenImg.sourceSize.height > 0 ? (frozenImg.sourceSize.height / Math.max(1, win.height)) : outputScale;
        return {
            x: Math.max(0, Math.round(selX * sx)),
            y: Math.max(0, Math.round(selY * sy)),
            w: Math.max(1, Math.round(selW * sx)),
            h: Math.max(1, Math.round(selH * sy))
        };
    }

    function openSelectionInEditor() {
        if (!hasSelection || selW < 2 || selH < 2) return;
        const r = physicalRect();
        CaptureCtrl.openEditorFromCrop(outputName, r.x, r.y, r.w, r.h);
    }

    function ocrSelectionAndQuit() {
        if (!hasSelection || selW < 2 || selH < 2) return;
        const r = physicalRect();
        CaptureCtrl.cropAndOcr(outputName, r.x, r.y, r.w, r.h);
        CaptureCtrl.quitApp();
    }

    function startRecordingSelectionAndQuit() {
        if (!hasSelection || selW < 2 || selH < 2) return;
        const gx = Math.round(outputX + selX);
        const gy = Math.round(outputY + selY);
        const gw = Math.max(2, Math.round(selW));
        const gh = Math.max(2, Math.round(selH));
        const geom = (CaptureCtrl.targetMode === "screen") ? "" : (gx + "," + gy + " " + gw + "x" + gh);
        if (CaptureCtrl.startRecording(outputName, geom)) {
            CaptureCtrl.quitApp();
        }
    }

    function copySelectionAndQuit() {
        if (!hasSelection || selW < 2 || selH < 2) return;
        const r = physicalRect();
        if (CaptureCtrl.cropAndCopy(outputName, r.x, r.y, r.w, r.h)) {
            CaptureCtrl.quitApp();
        }
    }

    function saveSelectionAndQuit(openVium) {
        if (!hasSelection || selW < 2 || selH < 2) return;
        const r = physicalRect();
        const saved = CaptureCtrl.cropAndSave(outputName, r.x, r.y, r.w, r.h);
        if (saved && saved.length > 0) {
            if (openVium) {
                CaptureCtrl.openInVium(saved);
            }
            CaptureCtrl.quitApp();
        }
    }

    function findWindowAt(px, py) {
        for (let i = 0; i < outputWindows.length; i++) {
            const w = outputWindows[i];
            if (px >= w.localX && px <= w.localX + w.width && py >= w.localY && py <= w.localY + w.height) {
                return w;
            }
        }
        return null;
    }

    // Frozen monitor frame (zero-copy RGBA8 from Rust)
    Image {
        id: frozenImg
        anchors.fill: parent
        cache: false
        asynchronous: false
        smooth: false
        fillMode: Image.Stretch
        source: "image://capture/frozen/" + encodeURIComponent(win.outputName) + "?gen=" + (CaptureCtrl ? CaptureCtrl.frameGeneration : 0)
    }

    // Dimmed mask around selection (4 rectangles for crisp, zero-shader performance)
    readonly property real maskX: hasSelection ? selX : (CaptureCtrl.targetMode === "window" && hoveredWindow ? Math.max(0, hoveredWindow.localX) : 0)
    readonly property real maskY: hasSelection ? selY : (CaptureCtrl.targetMode === "window" && hoveredWindow ? Math.max(0, hoveredWindow.localY) : 0)
    readonly property real maskW: hasSelection ? selW : (CaptureCtrl.targetMode === "window" && hoveredWindow ? Math.min(win.width - maskX, hoveredWindow.width) : (CaptureCtrl.targetMode === "screen" ? win.width : 0))
    readonly property real maskH: hasSelection ? selH : (CaptureCtrl.targetMode === "window" && hoveredWindow ? Math.min(win.height - maskY, hoveredWindow.height) : (CaptureCtrl.targetMode === "screen" ? win.height : 0))
    readonly property bool maskActive: maskW > 0 && maskH > 0

    // Full dim when nothing selected/hovered
    Rectangle {
        visible: !win.maskActive
        anchors.fill: parent
        color: Qt.rgba(0, 0, 0, 0.42)
    }

    // Top / Bottom / Left / Right dim bands when active
    Rectangle { visible: win.maskActive; x: 0; y: 0; width: win.width; height: Math.max(0, win.maskY); color: Qt.rgba(0, 0, 0, 0.46) }
    Rectangle { visible: win.maskActive; x: 0; y: win.maskY + win.maskH; width: win.width; height: Math.max(0, win.height - (win.maskY + win.maskH)); color: Qt.rgba(0, 0, 0, 0.46) }
    Rectangle { visible: win.maskActive; x: 0; y: win.maskY; width: Math.max(0, win.maskX); height: win.maskH; color: Qt.rgba(0, 0, 0, 0.46) }
    Rectangle { visible: win.maskActive; x: win.maskX + win.maskW; y: win.maskY; width: Math.max(0, win.width - (win.maskX + win.maskW)); height: win.maskH; color: Qt.rgba(0, 0, 0, 0.46) }

    // Selection / Window highlight border
    Rectangle {
        visible: win.maskActive
        x: win.maskX
        y: win.maskY
        width: win.maskW
        height: win.maskH
        color: "transparent"
        border.width: 1
        border.color: Theme.accent

        // Live dimension + window title badge
        Rectangle {
            anchors.left: parent.left
            anchors.bottom: parent.top
            anchors.bottomMargin: 4
            visible: parent.width > 4 && parent.height > 4
            height: 20
            width: dimText.implicitWidth + 12
            radius: Theme.radiusSmall
            color: Theme.bgBase
            border.width: Theme.borderWidth
            border.color: Theme.accent

            Text {
                id: dimText
                anchors.centerIn: parent
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSizeTiny
                color: Theme.fgPrimary
                text: {
                    const pr = win.hasSelection ? win.physicalRect() : {
                        w: Math.round(win.maskW * win.outputScale),
                        h: Math.round(win.maskH * win.outputScale)
                    };
                    const prefix = (!win.hasSelection && CaptureCtrl.targetMode === "window" && win.hoveredWindow)
                        ? (win.hoveredWindow.appId + " · ")
                        : "";
                    return prefix + pr.w + "×" + pr.h;
                }
            }
        }
    }

    // Full-screen interactive capture surface
    MouseArea {
        id: surface
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: CaptureCtrl.targetMode === "region" ? Qt.CrossCursor : Qt.PointingHandCursor

        onPressed: mouse => {
            if (mouse.button === Qt.RightButton) {
                if (win.hasSelection) {
                    win.hasSelection = false;
                    win.selW = 0;
                    win.selH = 0;
                } else {
                    CaptureCtrl.quitApp();
                }
                return;
            }

            if (CaptureCtrl.targetMode === "region") {
                win.dragging = true;
                win.hasSelection = true;
                win.dragStartX = mouse.x;
                win.dragStartY = mouse.y;
                win.selX = mouse.x;
                win.selY = mouse.y;
                win.selW = 1;
                win.selH = 1;
            } else if (CaptureCtrl.targetMode === "window") {
                const w = win.findWindowAt(mouse.x, mouse.y);
                if (w) {
                    win.selX = Math.max(0, w.localX);
                    win.selY = Math.max(0, w.localY);
                    win.selW = Math.min(win.width - win.selX, w.width);
                    win.selH = Math.min(win.height - win.selY, w.height);
                    win.hasSelection = true;
                }
            } else if (CaptureCtrl.targetMode === "screen") {
                win.selX = 0;
                win.selY = 0;
                win.selW = win.width;
                win.selH = win.height;
                win.hasSelection = true;
            }
        }

        onPositionChanged: mouse => {
            if (win.dragging) {
                win.selX = Math.min(win.dragStartX, mouse.x);
                win.selY = Math.min(win.dragStartY, mouse.y);
                win.selW = Math.max(1, Math.abs(mouse.x - win.dragStartX));
                win.selH = Math.max(1, Math.abs(mouse.y - win.dragStartY));
            } else if (CaptureCtrl.targetMode === "window" && !win.hasSelection) {
                win.hoveredWindow = win.findWindowAt(mouse.x, mouse.y);
            }
        }

        onReleased: {
            if (win.dragging) {
                win.dragging = false;
                if (win.selW < 4 || win.selH < 4) {
                    win.hasSelection = false;
                    win.selW = 0;
                    win.selH = 0;
                }
            }
        }

        onDoubleClicked: {
            if (win.hasSelection) {
                win.copySelectionAndQuit();
            }
        }
    }

    // Compact 28px Top TUI Dock (Estética Eamm Shell)
    Rectangle {
        id: topDock
        anchors.top: parent.top
        anchors.topMargin: 12
        anchors.horizontalCenter: parent.horizontalCenter
        height: 30
        width: dockRow.implicitWidth + 16
        radius: Theme.radiusPanel
        color: Theme.bgBase
        border.width: Theme.borderWidth
        border.color: Theme.borderStrong
        z: 10

        Row {
            id: dockRow
            anchors.centerIn: parent
            spacing: 6

            // Square indicator + title
            Row {
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6
                Rectangle {
                    width: 7
                    height: 7
                    radius: 1
                    anchors.verticalCenter: parent.verticalCenter
                    color: CaptureCtrl.actionMode === "record" ? Theme.danger : Theme.accent
                }
                Text {
                    text: "EAMM // CAPTURE"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeHeading
                    font.bold: true
                    color: Theme.fgPrimary
                }
            }

            Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

            // Mode selector: Photo | Record
            TuiButton {
                label: "Foto"
                icon: "󰄀"
                active: CaptureCtrl.actionMode === "photo"
                onClicked: CaptureCtrl.actionMode = "photo"
            }
            TuiButton {
                label: "Grabar"
                icon: "󰑋"
                active: CaptureCtrl.actionMode === "record"
                danger: CaptureCtrl.actionMode === "record"
                onClicked: CaptureCtrl.actionMode = "record"
            }
            TuiButton {
                label: "OCR"
                icon: "󰗊"
                active: CaptureCtrl.actionMode === "ocr"
                onClicked: CaptureCtrl.actionMode = "ocr"
            }

            Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

            // Target selector: Region | Window | Screen
            TuiButton {
                label: "Región"
                active: CaptureCtrl.targetMode === "region"
                onClicked: { win.hasSelection = false; CaptureCtrl.targetMode = "region"; }
            }
            TuiButton {
                label: "Ventana"
                active: CaptureCtrl.targetMode === "window"
                onClicked: { win.hasSelection = false; CaptureCtrl.targetMode = "window"; }
            }
            TuiButton {
                label: "Pantalla"
                active: CaptureCtrl.targetMode === "screen"
                onClicked: { win.hasSelection = false; CaptureCtrl.targetMode = "screen"; }
            }

            Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

            TuiButton {
                label: "HDR"
                active: CaptureCtrl.hdrEnabled
                onClicked: CaptureCtrl.hdrEnabled = !CaptureCtrl.hdrEnabled
            }

            TuiButton {
                label: "Esc"
                danger: true
                onClicked: CaptureCtrl.quitApp()
            }
        }
    }

    // Secondary Recording Options Bar (only visible in Record mode)
    Rectangle {
        visible: CaptureCtrl.actionMode === "record"
        anchors.top: topDock.bottom
        anchors.topMargin: 6
        anchors.horizontalCenter: parent.horizontalCenter
        height: 28
        width: recRow.implicitWidth + 14
        radius: Theme.radiusPanel
        color: Theme.bgBase
        border.width: Theme.borderWidth
        border.color: Theme.danger
        z: 10

        Row {
            id: recRow
            anchors.centerIn: parent
            spacing: 5

            Repeater {
                model: ["mp4", "gif", "apng", "webp"]
                TuiButton {
                    label: modelData.toUpperCase()
                    active: CaptureCtrl.recFormat === modelData
                    horizontalPadding: 6
                    onClicked: CaptureCtrl.recFormat = modelData
                }
            }

            Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

            Repeater {
                model: [
                    { label: "∞", val: 0 },
                    { label: "5s", val: 5 },
                    { label: "15s", val: 15 },
                    { label: "30s", val: 30 }
                ]
                TuiButton {
                    label: modelData.label
                    active: CaptureCtrl.recDuration === modelData.val
                    horizontalPadding: 6
                    onClicked: CaptureCtrl.recDuration = modelData.val
                }
            }

            Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

            TuiButton {
                label: "Audio"
                icon: CaptureCtrl.recAudio ? "󰕾" : "󰖁"
                active: CaptureCtrl.recAudio
                onClicked: CaptureCtrl.recAudio = !CaptureCtrl.recAudio
            }
        }
    }

    // Quick Action Bar shown once a region/window/screen is selected
    Rectangle {
        visible: win.hasSelection && !win.dragging
        x: Math.min(Math.max(12, win.selX + win.selW - width), win.width - width - 12)
        y: Math.min(win.selY + win.selH + 8, win.height - height - 12)
        height: 30
        width: actionRow.implicitWidth + 14
        radius: Theme.radiusPanel
        color: Theme.bgBase
        border.width: Theme.borderWidth
        border.color: CaptureCtrl.actionMode === "record" ? Theme.danger : Theme.accent
        z: 10

        Row {
            id: actionRow
            anchors.centerIn: parent
            spacing: 6

            TuiButton {
                visible: CaptureCtrl.actionMode === "record"
                label: "Grabar " + CaptureCtrl.recFormat.toUpperCase() + " [↵]"
                icon: "󰑋"
                danger: true
                onClicked: win.startRecordingSelectionAndQuit()
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "ocr"
                label: "Extraer OCR [↵]"
                icon: "󰗊"
                primary: true
                onClicked: win.ocrSelectionAndQuit()
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "photo"
                label: "Editar [E]"
                icon: "󰏫"
                primary: true
                onClicked: win.openSelectionInEditor()
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "photo"
                label: "Copiar [↵]"
                icon: "󰆏"
                onClicked: win.copySelectionAndQuit()
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "photo"
                label: "OCR [O]"
                icon: "󰗊"
                onClicked: win.ocrSelectionAndQuit()
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "photo"
                label: "Guardar [S]"
                icon: "󰆓"
                onClicked: win.saveSelectionAndQuit(false)
            }
            TuiButton {
                visible: CaptureCtrl.actionMode === "photo"
                label: "Vium [V]"
                icon: "󰋩"
                onClicked: win.saveSelectionAndQuit(true)
            }
            TuiButton {
                label: "Limpiar"
                onClicked: {
                    win.hasSelection = false;
                    win.selW = 0;
                    win.selH = 0;
                }
            }
        }
    }

    // Keyboard shortcuts
    Item {
        anchors.fill: parent
        focus: true
        Keys.onPressed: event => {
            if (event.key === Qt.Key_Escape) {
                if (win.hasSelection) {
                    win.hasSelection = false;
                    win.selW = 0;
                    win.selH = 0;
                } else {
                    CaptureCtrl.quitApp();
                }
                event.accepted = true;
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                if (win.hasSelection) {
                    if (CaptureCtrl.actionMode === "record") {
                        win.startRecordingSelectionAndQuit();
                    } else if (CaptureCtrl.actionMode === "ocr") {
                        win.ocrSelectionAndQuit();
                    } else {
                        win.copySelectionAndQuit();
                    }
                    event.accepted = true;
                }
            } else if (event.key === Qt.Key_O && win.hasSelection) {
                win.ocrSelectionAndQuit();
                event.accepted = true;
            } else if (event.key === Qt.Key_E && win.hasSelection) {
                win.openSelectionInEditor();
                event.accepted = true;
            } else if (event.key === Qt.Key_S && win.hasSelection) {
                win.saveSelectionAndQuit(false);
                event.accepted = true;
            } else if (event.key === Qt.Key_V && win.hasSelection) {
                win.saveSelectionAndQuit(true);
                event.accepted = true;
            } else if (event.key === Qt.Key_1) {
                win.hasSelection = false;
                CaptureCtrl.targetMode = "region";
                event.accepted = true;
            } else if (event.key === Qt.Key_2) {
                win.hasSelection = false;
                CaptureCtrl.targetMode = "window";
                event.accepted = true;
            } else if (event.key === Qt.Key_3) {
                win.hasSelection = false;
                CaptureCtrl.targetMode = "screen";
                event.accepted = true;
            }
        }
    }
}
