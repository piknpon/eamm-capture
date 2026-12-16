import QtQuick
import QtQuick.Window
import EammCapture
import "components"

Window {
    id: ed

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

    width: 1120
    height: 740
    minimumWidth: 780
    minimumHeight: 520
    visible: true
    color: Theme.bgBase
    title: "EAMM // CAPTURE — Editor 1:1"

    property string activeTool: "arrow" // crop | pen | arrow | box | highlight | redact | step | text
    property string activeColor: "#f38ba8"
    property real strokeWidth: 3.5
    property string exportFormat: "png" // png | webp | heic
    property bool polishPanelOpen: false
    property string cropRatioId: "free" // free | 1:1 | 16:9 | 9:16 | 4:3 | 5:4 | 3:2
    property real cropAspect: 0.0       // 0 = free, >0 = width/height in pixels

    // Polish local controls synced to Rust
    property bool polishEnabled: false
    property string polishPreset: "theme"
    property int polishPadding: 48
    property int polishRadius: 12
    property bool polishShadow: true

    // Live drag state in normalized [0..1] coordinates relative to the BASE image
    property bool drawing: false
    property var penPoints: []
    property real dragStartX: 0
    property real dragStartY: 0
    property real dragCurX: 0
    property real dragCurY: 0

    // Inline text tool prompt state
    property bool textPromptOpen: false
    property real textPromptNormX: 0.5
    property real textPromptNormY: 0.5

    readonly property var st: CaptureCtrl ? CaptureCtrl.editorState : ({})
    readonly property int baseW: st.baseWidth || 1
    readonly property int baseH: st.baseHeight || 1
    readonly property int outW: st.outputWidth || baseW
    readonly property int outH: st.outputHeight || baseH
    readonly property int padPx: polishEnabled ? polishPadding : 0

    function syncPolish() {
        CaptureCtrl.setPolish(polishEnabled, polishPreset, polishPadding, polishRadius, polishShadow);
    }

    // Convert mouse (x, y) inside previewImg painted rect to normalized [0..1] coords of the base image
    function mouseToBaseNorm(mx, my) {
        const pw = Math.max(1, previewImg.paintedWidth);
        const ph = Math.max(1, previewImg.paintedHeight);
        const ox = (previewImg.width - pw) * 0.5;
        const oy = (previewImg.height - ph) * 0.5;
        const outNx = (mx - ox) / pw;
        const outNy = (my - oy) / ph;
        // Account for polish padding when active
        const pxX = outNx * outW - padPx;
        const pxY = outNy * outH - padPx;
        return {
            x: Math.max(0.0, Math.min(1.0, pxX / Math.max(1, baseW))),
            y: Math.max(0.0, Math.min(1.0, pxY / Math.max(1, baseH)))
        };
    }

    function baseNormToPreview(nx, ny) {
        const pw = Math.max(1, previewImg.paintedWidth);
        const ph = Math.max(1, previewImg.paintedHeight);
        const ox = (previewImg.width - pw) * 0.5;
        const oy = (previewImg.height - ph) * 0.5;
        const outNx = (nx * baseW + padPx) / Math.max(1, outW);
        const outNy = (ny * baseH + padPx) / Math.max(1, outH);
        return { x: ox + outNx * pw, y: oy + outNy * ph };
    }

    // Computes aspect-constrained crop rect in normalized [0..1] base coordinates
    function computeCropNormRect(sx, sy, cx, cy) {
        if (cropAspect <= 0.0) {
            return {
                x: Math.min(sx, cx),
                y: Math.min(sy, cy),
                w: Math.abs(cx - sx),
                h: Math.abs(cy - sy)
            };
        }
        const bw = Math.max(1, baseW);
        const bh = Math.max(1, baseH);
        const sxPx = sx * bw;
        const syPx = sy * bh;
        const dxPx = (cx - sx) * bw;
        const dyPx = (cy - sy) * bh;
        const dirX = dxPx >= 0 ? 1 : -1;
        const dirY = dyPx >= 0 ? 1 : -1;
        let wPx = Math.abs(dxPx);
        let hPx = Math.abs(dyPx);

        if (wPx / Math.max(1, hPx) > cropAspect) {
            wPx = hPx * cropAspect;
        } else {
            hPx = wPx / cropAspect;
        }

        // Clamp within image bounds preserving aspect ratio
        const maxW = dirX > 0 ? (bw - sxPx) : sxPx;
        const maxH = dirY > 0 ? (bh - syPx) : syPx;
        if (wPx > maxW) {
            wPx = maxW;
            hPx = wPx / cropAspect;
        }
        if (hPx > maxH) {
            hPx = maxH;
            wPx = hPx * cropAspect;
        }

        const x0 = dirX > 0 ? sxPx : (sxPx - wPx);
        const y0 = dirY > 0 ? syPx : (syPx - hPx);
        return {
            x: Math.max(0.0, x0 / bw),
            y: Math.max(0.0, y0 / bh),
            w: Math.max(0.0, wPx / bw),
            h: Math.max(0.0, hPx / bh)
        };
    }

    // Applies the largest centered crop matching the selected aspect ratio in 1 click
    function applyCenteredAspectCrop() {
        if (cropAspect <= 0.0) return;
        const bw = Math.max(1, baseW);
        const bh = Math.max(1, baseH);
        const imgRatio = bw / bh;
        let wPx = bw;
        let hPx = bh;
        if (imgRatio > cropAspect) {
            wPx = bh * cropAspect;
        } else {
            hPx = bw / cropAspect;
        }
        const nx = (bw - wPx) * 0.5 / bw;
        const ny = (bh - hPx) * 0.5 / bh;
        CaptureCtrl.editorCropNorm(nx, ny, wPx / bw, hPx / bh);
        activeTool = "arrow";
    }

    function commitTextAnnotation() {
        const txt = textInput.text.trim();
        textPromptOpen = false;
        textInput.text = "";
        if (txt.length === 0) return;
        const payload = JSON.stringify({
            kind: "text",
            pos: [textPromptNormX, textPromptNormY],
            text: txt,
            color: activeColor,
            size: 20.0
        });
        CaptureCtrl.addAnnotationJson(payload);
    }

    Rectangle {
        anchors.fill: parent
        color: Theme.bgBase
        border.width: Theme.borderWidth
        border.color: Theme.borderStrong

        // 1. HEADER BAR
        Rectangle {
            id: headerBar
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 36
            color: Theme.bgOverlay
            border.width: Theme.borderWidth
            border.color: Theme.border

            Row {
                anchors.left: parent.left
                anchors.leftMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8

                Rectangle {
                    width: 7; height: 7; radius: 1
                    anchors.verticalCenter: parent.verticalCenter
                    color: Theme.accent
                }
                Text {
                    text: (ed.st.hasSourceFile && ed.st.sourceName)
                        ? ("EAMM // CAPTURE  ·  " + ed.st.sourceName)
                        : "EAMM // CAPTURE"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeHeading
                    font.bold: true
                    color: Theme.fgPrimary
                }
                Text {
                    text: "│"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeBody
                    color: Theme.borderStrong
                }
                Rectangle {
                    height: 20
                    width: resText.implicitWidth + 10
                    radius: Theme.radiusSmall
                    color: Theme.bgSurface
                    border.width: 1
                    border.color: Theme.border
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        id: resText
                        anchors.centerIn: parent
                        text: ed.outW + "×" + ed.outH + " 1:1"
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSizeTiny
                        color: Theme.accent
                    }
                }
            }

            Row {
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6

                // Format selector
                Repeater {
                    model: ["png", "webp", "heic"]
                    TuiButton {
                        label: modelData.toUpperCase()
                        active: ed.exportFormat === modelData
                        horizontalPadding: 6
                        onClicked: ed.exportFormat = modelData
                    }
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                TuiButton {
                    label: "Copiar [^C]"
                    icon: "󰆏"
                    primary: true
                    onClicked: CaptureCtrl.editorCopy()
                }
                TuiButton {
                    label: "Guardar [^S]"
                    icon: "󰆓"
                    onClicked: CaptureCtrl.editorSave(ed.exportFormat)
                }
                TuiButton {
                    visible: ed.st.hasSourceFile === true
                    label: "Sobrescribir [^⇧S]"
                    icon: "󰆔"
                    onClicked: CaptureCtrl.editorSaveOverwrite()
                }
                TuiButton {
                    label: "Vium [V]"
                    icon: "󰋩"
                    onClicked: {
                        const saved = CaptureCtrl.editorSave(ed.exportFormat);
                        if (saved && saved.length > 0) {
                            CaptureCtrl.openInVium(saved);
                        }
                    }
                }
            }
        }

        // 2. TOOLSTRIP
        Rectangle {
            id: toolBar
            anchors.top: headerBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            height: 34
            color: Theme.bgBase
            border.width: Theme.borderWidth
            border.color: Theme.border

            Row {
                anchors.left: parent.left
                anchors.leftMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Repeater {
                    model: [
                        { id: "crop",      label: "Crop [C]",  icon: "󰩬" },
                        { id: "pen",       label: "Pen [P]",   icon: "󰏫" },
                        { id: "arrow",     label: "Arrow [A]", icon: "󰁔" },
                        { id: "box",       label: "Box [B]",   icon: "󰄱" },
                        { id: "highlight", label: "Hi [H]",    icon: "󰸱" },
                        { id: "redact",    label: "Redact [X]",icon: "󰗹" },
                        { id: "step",      label: "Step [N]",  icon: "󰎤" },
                        { id: "text",      label: "Text [T]",  icon: "󰊄" }
                    ]
                    TuiButton {
                        label: modelData.label
                        icon: modelData.icon
                        active: ed.activeTool === modelData.id
                        horizontalPadding: 6
                        onClicked: ed.activeTool = modelData.id
                    }
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                // Semantic color swatches
                Repeater {
                    model: [
                        Theme.danger.toString(),
                        Theme.accent.toString(),
                        Theme.warning.toString(),
                        Theme.success.toString(),
                        Theme.accentAlt.toString(),
                        "#ffffff"
                    ]
                    Rectangle {
                        width: 18; height: 18; radius: Theme.radiusSmall
                        anchors.verticalCenter: parent.verticalCenter
                        color: modelData
                        border.width: ed.activeColor.toLowerCase() === modelData.toLowerCase() ? 2 : 1
                        border.color: ed.activeColor.toLowerCase() === modelData.toLowerCase() ? Theme.fgPrimary : Theme.border
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: ed.activeColor = modelData
                        }
                    }
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                // Stroke widths
                Repeater {
                    model: [
                        { label: "S", val: 2.0 },
                        { label: "M", val: 3.5 },
                        { label: "L", val: 6.0 }
                    ]
                    TuiButton {
                        label: modelData.label
                        active: Math.abs(ed.strokeWidth - modelData.val) < 0.2
                        horizontalPadding: 6
                        onClicked: ed.strokeWidth = modelData.val
                    }
                }
            }

            Row {
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                TuiButton {
                    label: "Undo"
                    icon: "󰕌"
                    onClicked: CaptureCtrl.editorUndo()
                }
                TuiButton {
                    label: "Redo"
                    icon: "󰑎"
                    onClicked: CaptureCtrl.editorRedo()
                }
                TuiButton {
                    label: "Limpiar"
                    danger: true
                    onClicked: CaptureCtrl.editorClear()
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                TuiButton {
                    label: "Rotar [R]"
                    icon: "󰑓"
                    horizontalPadding: 6
                    onClicked: CaptureCtrl.editorRotate90()
                }
                TuiButton {
                    label: "Flip [F]"
                    icon: "󰤼"
                    horizontalPadding: 6
                    onClicked: CaptureCtrl.editorFlipH()
                }
                TuiButton {
                    label: "OCR [O]"
                    icon: "󰗊"
                    horizontalPadding: 6
                    onClicked: CaptureCtrl.editorRunOcr()
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                TuiButton {
                    label: "Polish"
                    icon: "󰔎"
                    active: ed.polishPanelOpen || ed.polishEnabled
                    onClicked: {
                        ed.polishPanelOpen = !ed.polishPanelOpen;
                        if (ed.polishPanelOpen && !ed.polishEnabled) {
                            ed.polishEnabled = true;
                            ed.syncPolish();
                        }
                    }
                }
            }
        }

        // 2B. CROP ASPECT RATIO SUB-BAR (visible only when Crop tool is active)
        Rectangle {
            id: cropBar
            visible: ed.activeTool === "crop"
            anchors.top: toolBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            height: visible ? 30 : 0
            color: Theme.bgOverlay
            border.width: visible ? Theme.borderWidth : 0
            border.color: Theme.accentAlt

            Row {
                anchors.left: parent.left
                anchors.leftMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                spacing: 6

                Text {
                    text: "PROPORCIÓN RECORTE:"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeTiny
                    font.bold: true
                    color: Theme.accentAlt
                    anchors.verticalCenter: parent.verticalCenter
                }

                Repeater {
                    model: [
                        { id: "free", label: "Libre", ratio: 0.0 },
                        { id: "1:1",  label: "1:1",   ratio: 1.0 },
                        { id: "16:9", label: "16:9",  ratio: 16.0 / 9.0 },
                        { id: "9:16", label: "9:16",  ratio: 9.0 / 16.0 },
                        { id: "4:3",  label: "4:3",   ratio: 4.0 / 3.0 },
                        { id: "5:4",  label: "5:4",   ratio: 5.0 / 4.0 },
                        { id: "3:2",  label: "3:2",   ratio: 3.0 / 2.0 }
                    ]
                    TuiButton {
                        label: modelData.label
                        active: ed.cropRatioId === modelData.id
                        horizontalPadding: 7
                        onClicked: {
                            ed.cropRatioId = modelData.id;
                            ed.cropAspect = modelData.ratio;
                        }
                    }
                }

                Rectangle { width: 1; height: 14; color: Theme.border; anchors.verticalCenter: parent.verticalCenter }

                TuiButton {
                    visible: ed.cropAspect > 0.0
                    label: "Centrar " + ed.cropRatioId + " [↵]"
                    icon: "󰩬"
                    primary: true
                    onClicked: ed.applyCenteredAspectCrop()
                }
            }
        }

        // 3. MAIN WORKSPACE (Canvas + optional Polish Sidebar)
        Item {
            id: workspace
            anchors.top: cropBar.bottom
            anchors.bottom: statusLine.top
            anchors.left: parent.left
            anchors.right: parent.right

            // Canvas container
            Rectangle {
                id: canvasPane
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: polishPanel.visible ? polishPanel.left : parent.right
                color: Theme.bgOverlay
                clip: true

                Image {
                    id: previewImg
                    anchors.fill: parent
                    anchors.margins: 16
                    fillMode: Image.PreserveAspectFit
                    cache: false
                    asynchronous: false
                    smooth: true
                    source: "image://capture/editor?gen=" + (CaptureCtrl ? CaptureCtrl.editorGeneration : 0)
                }

                // Lightweight live preview while dragging (Rust renders 1:1 on release)
                Canvas {
                    id: livePreview
                    anchors.fill: previewImg
                    visible: ed.drawing
                    onPaint: {
                        const ctx = getContext("2d");
                        ctx.clearRect(0, 0, width, height);
                        if (!ed.drawing) return;

                        ctx.strokeStyle = ed.activeTool === "redact" ? Theme.warning : ed.activeColor;
                        ctx.fillStyle = ed.activeColor;
                        ctx.lineWidth = Math.max(2, ed.strokeWidth);
                        ctx.lineCap = "round";
                        ctx.lineJoin = "round";

                        if (ed.activeTool === "pen" && ed.penPoints.length > 1) {
                            ctx.beginPath();
                            const p0 = ed.baseNormToPreview(ed.penPoints[0][0], ed.penPoints[0][1]);
                            ctx.moveTo(p0.x, p0.y);
                            for (let i = 1; i < ed.penPoints.length; i++) {
                                const pi = ed.baseNormToPreview(ed.penPoints[i][0], ed.penPoints[i][1]);
                                ctx.lineTo(pi.x, pi.y);
                            }
                            ctx.stroke();
                        } else if (ed.activeTool === "arrow") {
                            const p1 = ed.baseNormToPreview(ed.dragStartX, ed.dragStartY);
                            const p2 = ed.baseNormToPreview(ed.dragCurX, ed.dragCurY);
                            ctx.beginPath();
                            ctx.moveTo(p1.x, p1.y);
                            ctx.lineTo(p2.x, p2.y);
                            ctx.stroke();
                        } else if (ed.activeTool === "crop") {
                            const nr = ed.computeCropNormRect(ed.dragStartX, ed.dragStartY, ed.dragCurX, ed.dragCurY);
                            const p1 = ed.baseNormToPreview(nr.x, nr.y);
                            const p2 = ed.baseNormToPreview(nr.x + nr.w, nr.y + nr.h);
                            const rx = p1.x;
                            const ry = p1.y;
                            const rw = p2.x - p1.x;
                            const rh = p2.y - p1.y;
                            ctx.strokeStyle = Theme.accentAlt;
                            ctx.setLineDash([6, 4]);
                            ctx.strokeRect(rx, ry, rw, rh);
                            ctx.setLineDash([]);
                            const pxW = Math.round(nr.w * ed.baseW);
                            const pxH = Math.round(nr.h * ed.baseH);
                            const tag = (ed.cropAspect > 0 ? (ed.cropRatioId + " · ") : "") + pxW + "×" + pxH;
                            ctx.fillStyle = Theme.bgBase;
                            ctx.fillRect(rx, Math.max(0, ry - 20), tag.length * 7 + 10, 18);
                            ctx.fillStyle = Theme.fgPrimary;
                            ctx.font = "10px monospace";
                            ctx.fillText(tag, rx + 5, Math.max(13, ry - 7));
                        } else if (ed.activeTool === "box" || ed.activeTool === "highlight" || ed.activeTool === "redact") {
                            const p1 = ed.baseNormToPreview(ed.dragStartX, ed.dragStartY);
                            const p2 = ed.baseNormToPreview(ed.dragCurX, ed.dragCurY);
                            const rx = Math.min(p1.x, p2.x);
                            const ry = Math.min(p1.y, p2.y);
                            const rw = Math.abs(p2.x - p1.x);
                            const rh = Math.abs(p2.y - p1.y);
                            if (ed.activeTool === "highlight") {
                                ctx.globalAlpha = 0.34;
                                ctx.fillRect(rx, ry, rw, rh);
                                ctx.globalAlpha = 1.0;
                            } else {
                                ctx.strokeRect(rx, ry, rw, rh);
                            }
                        }
                    }
                }

                MouseArea {
                    anchors.fill: previewImg
                    cursorShape: Qt.CrossCursor
                    onPressed: mouse => {
                        const pt = ed.mouseToBaseNorm(mouse.x, mouse.y);
                        if (ed.activeTool === "step") {
                            const nextNum = ed.st.nextStep || 1;
                            CaptureCtrl.addAnnotationJson(JSON.stringify({
                                kind: "step",
                                pos: [pt.x, pt.y],
                                number: nextNum,
                                color: ed.activeColor
                            }));
                            return;
                        }
                        if (ed.activeTool === "text") {
                            ed.textPromptNormX = pt.x;
                            ed.textPromptNormY = pt.y;
                            ed.textPromptOpen = true;
                            textInput.forceActiveFocus();
                            return;
                        }
                        ed.drawing = true;
                        ed.dragStartX = pt.x;
                        ed.dragStartY = pt.y;
                        ed.dragCurX = pt.x;
                        ed.dragCurY = pt.y;
                        if (ed.activeTool === "pen") {
                            ed.penPoints = [[pt.x, pt.y]];
                        }
                        livePreview.requestPaint();
                    }

                    onPositionChanged: mouse => {
                        if (!ed.drawing) return;
                        const pt = ed.mouseToBaseNorm(mouse.x, mouse.y);
                        ed.dragCurX = pt.x;
                        ed.dragCurY = pt.y;
                        if (ed.activeTool === "pen") {
                            ed.penPoints.push([pt.x, pt.y]);
                        }
                        livePreview.requestPaint();
                    }

                    onReleased: {
                        if (!ed.drawing) return;
                        ed.drawing = false;
                        livePreview.requestPaint();

                        if (ed.activeTool === "pen" && ed.penPoints.length >= 2) {
                            CaptureCtrl.addAnnotationJson(JSON.stringify({
                                kind: "pen",
                                points: ed.penPoints,
                                color: ed.activeColor,
                                stroke_width: ed.strokeWidth
                            }));
                            ed.penPoints = [];
                        } else if (ed.activeTool === "arrow") {
                            CaptureCtrl.addAnnotationJson(JSON.stringify({
                                kind: "arrow",
                                start: [ed.dragStartX, ed.dragStartY],
                                end: [ed.dragCurX, ed.dragCurY],
                                color: ed.activeColor,
                                stroke_width: ed.strokeWidth
                            }));
                        } else if (ed.activeTool === "crop") {
                            const nr = ed.computeCropNormRect(ed.dragStartX, ed.dragStartY, ed.dragCurX, ed.dragCurY);
                            if (nr.w < 0.005 || nr.h < 0.005) return;
                            CaptureCtrl.editorCropNorm(nr.x, nr.y, nr.w, nr.h);
                            ed.activeTool = "arrow";
                        } else if (ed.activeTool === "box" || ed.activeTool === "highlight" || ed.activeTool === "redact") {
                            const rx = Math.min(ed.dragStartX, ed.dragCurX);
                            const ry = Math.min(ed.dragStartY, ed.dragCurY);
                            const rw = Math.abs(ed.dragCurX - ed.dragStartX);
                            const rh = Math.abs(ed.dragCurY - ed.dragStartY);
                            if (rw < 0.005 || rh < 0.005) return;
                            if (ed.activeTool === "box") {
                                CaptureCtrl.addAnnotationJson(JSON.stringify({
                                    kind: "box",
                                    rect: [rx, ry, rw, rh],
                                    color: ed.activeColor,
                                    stroke_width: ed.strokeWidth
                                }));
                            } else if (ed.activeTool === "highlight") {
                                CaptureCtrl.addAnnotationJson(JSON.stringify({
                                    kind: "highlight",
                                    rect: [rx, ry, rw, rh],
                                    color: ed.activeColor,
                                    opacity: 0.34
                                }));
                            } else {
                                CaptureCtrl.addAnnotationJson(JSON.stringify({
                                    kind: "redact",
                                    rect: [rx, ry, rw, rh],
                                    block_size: 16
                                }));
                            }
                        }
                    }
                }

                // Inline Text Input Modal
                Rectangle {
                    visible: ed.textPromptOpen
                    anchors.centerIn: parent
                    width: 320
                    height: 76
                    radius: Theme.radiusPanel
                    color: Theme.bgBase
                    border.width: 1
                    border.color: Theme.accent
                    z: 20

                    Column {
                        anchors.fill: parent
                        anchors.margins: 10
                        spacing: 8

                        Text {
                            text: "ANOTACIÓN DE TEXTO [↵ Confirmar · Esc Cancelar]"
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontSizeTiny
                            color: Theme.fgMuted
                        }

                        Rectangle {
                            width: parent.width
                            height: 28
                            radius: Theme.radiusSmall
                            color: Theme.bgSurface
                            border.width: 1
                            border.color: Theme.accent

                            TextInput {
                                id: textInput
                                anchors.fill: parent
                                anchors.margins: 6
                                font.family: Theme.fontFamily
                                font.pixelSize: Theme.fontSizeBody
                                color: Theme.fgPrimary
                                selectionColor: Theme.accent
                                onAccepted: ed.commitTextAnnotation()
                                Keys.onEscapePressed: {
                                    ed.textPromptOpen = false;
                                    textInput.text = "";
                                }
                            }
                        }
                    }
                }
            }

            // Collapsible Polish Sidebar
            Rectangle {
                id: polishPanel
                visible: ed.polishPanelOpen
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.right: parent.right
                width: 224
                color: Theme.bgBase
                border.width: Theme.borderWidth
                border.color: Theme.border

                Column {
                    anchors.fill: parent
                    anchors.margins: 12
                    spacing: 12

                    Row {
                        width: parent.width
                        spacing: 8
                        Text {
                            text: "POLISH 1:1"
                            font.family: Theme.fontFamily
                            font.pixelSize: Theme.fontSizeHeading
                            font.bold: true
                            color: Theme.warning
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        TuiButton {
                            label: ed.polishEnabled ? "ON" : "OFF"
                            active: ed.polishEnabled
                            onClicked: {
                                ed.polishEnabled = !ed.polishEnabled;
                                ed.syncPolish();
                            }
                        }
                    }

                    Text {
                        text: "FONDO DEGRADADO"
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSizeTiny
                        color: Theme.fgMuted
                    }

                    Flow {
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: ["theme", "catppuccin", "sunset", "ocean", "emerald"]
                            TuiButton {
                                label: modelData
                                active: ed.polishPreset === modelData
                                onClicked: {
                                    ed.polishPreset = modelData;
                                    ed.polishEnabled = true;
                                    ed.syncPolish();
                                }
                            }
                        }
                    }

                    Text {
                        text: "PADDING: " + ed.polishPadding + "px"
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSizeTiny
                        color: Theme.fgSecondary
                    }
                    Row {
                        spacing: 4
                        Repeater {
                            model: [16, 32, 48, 72, 96]
                            TuiButton {
                                label: modelData.toString()
                                active: ed.polishPadding === modelData
                                horizontalPadding: 6
                                onClicked: {
                                    ed.polishPadding = modelData;
                                    ed.polishEnabled = true;
                                    ed.syncPolish();
                                }
                            }
                        }
                    }

                    Text {
                        text: "ESQUINAS: " + ed.polishRadius + "px"
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSizeTiny
                        color: Theme.fgSecondary
                    }
                    Row {
                        spacing: 4
                        Repeater {
                            model: [0, 6, 12, 20, 28]
                            TuiButton {
                                label: modelData.toString()
                                active: ed.polishRadius === modelData
                                horizontalPadding: 6
                                onClicked: {
                                    ed.polishRadius = modelData;
                                    ed.polishEnabled = true;
                                    ed.syncPolish();
                                }
                            }
                        }
                    }

                    TuiButton {
                        label: ed.polishShadow ? "Sombra suave: ON" : "Sombra suave: OFF"
                        active: ed.polishShadow
                        onClicked: {
                            ed.polishShadow = !ed.polishShadow;
                            ed.polishEnabled = true;
                            ed.syncPolish();
                        }
                    }
                }
            }
        }

        // 4. TUI STATUSLINE
        Rectangle {
            id: statusLine
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            height: 24
            color: Theme.bgOverlay
            border.width: Theme.borderWidth
            border.color: Theme.border

            Row {
                anchors.left: parent.left
                anchors.leftMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8

                Rectangle {
                    height: 16
                    width: modeBadgeText.implicitWidth + 10
                    radius: Theme.radiusSmall
                    color: ed.polishPanelOpen ? Theme.warning : Theme.accent
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        id: modeBadgeText
                        anchors.centerIn: parent
                        text: ed.polishPanelOpen ? "POLISH" : "ANNOTATE"
                        font.family: Theme.fontFamily
                        font.pixelSize: Theme.fontSizeTiny
                        font.bold: true
                        color: Theme.fgOnAccent
                    }
                }

                Text {
                    text: (ed.st.annotationCount || 0) + " marcas"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeTiny
                    color: Theme.fgSecondary
                    anchors.verticalCenter: parent.verticalCenter
                }

                Text {
                    text: "│  [P/A/B/H/X/N/T]  [^Z/^Y]  [^C/^S]  [Esc]"
                    font.family: Theme.fontFamily
                    font.pixelSize: Theme.fontSizeTiny
                    color: Theme.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Text {
                anchors.right: parent.right
                anchors.rightMargin: 10
                anchors.verticalCenter: parent.verticalCenter
                text: CaptureCtrl ? CaptureCtrl.statusMessage : ""
                font.family: Theme.fontFamily
                font.pixelSize: Theme.fontSizeTiny
                color: Theme.success
            }
        }
    }

    // Keyboard shortcuts
    Item {
        anchors.fill: parent
        focus: !ed.textPromptOpen
        Keys.onPressed: event => {
            const ctrl = (event.modifiers & Qt.ControlModifier) !== 0;
            if (ctrl && event.key === Qt.Key_Z) {
                if (event.modifiers & Qt.ShiftModifier) CaptureCtrl.editorRedo();
                else CaptureCtrl.editorUndo();
                event.accepted = true;
            } else if (ctrl && event.key === Qt.Key_Y) {
                CaptureCtrl.editorRedo();
                event.accepted = true;
            } else if (ctrl && event.key === Qt.Key_C) {
                CaptureCtrl.editorCopy();
                event.accepted = true;
            } else if (ctrl && event.key === Qt.Key_S) {
                if ((event.modifiers & Qt.ShiftModifier) && ed.st.hasSourceFile) {
                    CaptureCtrl.editorSaveOverwrite();
                } else {
                    CaptureCtrl.editorSave(ed.exportFormat);
                }
                event.accepted = true;
            } else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && ed.activeTool === "crop" && ed.cropAspect > 0.0) {
                ed.applyCenteredAspectCrop();
                event.accepted = true;
            } else if (event.key === Qt.Key_C) {
                ed.activeTool = "crop"; event.accepted = true;
            } else if (event.key === Qt.Key_F) {
                CaptureCtrl.editorFlipH(); event.accepted = true;
            } else if (event.key === Qt.Key_P) {
                ed.activeTool = "pen"; event.accepted = true;
            } else if (event.key === Qt.Key_A) {
                ed.activeTool = "arrow"; event.accepted = true;
            } else if (event.key === Qt.Key_B) {
                ed.activeTool = "box"; event.accepted = true;
            } else if (event.key === Qt.Key_H) {
                ed.activeTool = "highlight"; event.accepted = true;
            } else if (event.key === Qt.Key_X) {
                ed.activeTool = "redact"; event.accepted = true;
            } else if (event.key === Qt.Key_N) {
                ed.activeTool = "step"; event.accepted = true;
            } else if (event.key === Qt.Key_T) {
                ed.activeTool = "text"; event.accepted = true;
            } else if (event.key === Qt.Key_R) {
                CaptureCtrl.editorRotate90(); event.accepted = true;
            } else if (event.key === Qt.Key_O) {
                CaptureCtrl.editorRunOcr(); event.accepted = true;
            } else if (event.key === Qt.Key_V) {
                const saved = CaptureCtrl.editorSave(ed.exportFormat);
                if (saved && saved.length > 0) CaptureCtrl.openInVium(saved);
                event.accepted = true;
            } else if (event.key === Qt.Key_Escape) {
                CaptureCtrl.quitApp();
                event.accepted = true;
            }
        }
    }
}
