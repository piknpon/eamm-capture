# eamm-capture

Suite nativa de captura, edición de imágenes **1:1**, OCR y grabación de pantalla para la familia **Eamm Shell** — motor en **Rust** + interfaz **Qt6 / QML 6** con estética *TUI Moderno*.

## Capacidades

- **Overlay multi-monitor & HiDPI (`capture-core`)**: captura directa a RAM (PPM sin disco), recorte en `<2ms`, entrega **zero-copy** (`Arc<[u8]>` → `QImage`) y detección de ventanas multi-WM (**Hyprland**, **Sway**, **Niri**).
- **Editor Vectorial 1:1 (`tiny-skia`)**: `Pen`, `Arrow`, `Box`, `Highlight`, `Redact` real (mosaico irreversible sobre píxeles reales), `Step` numerado, `Text`, `Rotar 90°`, **Undo / Redo** y composición **Polish** (degradados, padding, esquinas redondeadas, sombra suave) sin pérdida de resolución.
- **Modo Editor de Archivos (integrable con `eamm-vium-vium`)**: abre cualquier imagen (`PNG`, `JPEG`, `WebP`, `HEIC`, `AVIF`, `BMP`) directamente en el editor 1:1 con `eamm-capture edit <ruta>` o `eamm-capture <ruta>`.
- **OCR (`tesseract`)**: extracción directa desde RAM (`eamm-capture ocr` o botón `OCR [O]` en el editor) con copiado automático al portapapeles Wayland.
- **Grabación (`wf-recorder` + `ffmpeg`)**: `MP4`, `GIF`, `APNG`, `WebP`, audio, límite de duración, tonemap `HDR→SDR`, actualización atómica de `$XDG_RUNTIME_DIR/eamm-capture/state.json` y parada limpia con `eamm-capture stop`.

## Uso CLI

```bash
eamm-capture region                         # Overlay congelado en modo región
eamm-capture window                         # Overlay con detección de ventanas (Hyprland/Sway/Niri)
eamm-capture fullscreen [--direct]          # Captura completa (o guardado rápido sin UI)
eamm-capture edit /ruta/a/imagen.png        # Abre una imagen existente en el editor 1:1
eamm-capture ocr                            # Selección -> OCR directo al portapapeles
eamm-capture record [--format mp4|gif|apng|webp] [--duration 15] [--audio] [--hdr]
eamm-capture stop                           # Detiene grabación activa limpiamente
```

## Compilación (Nix)

```bash
nix develop -c cargo test
nix develop -c cargo clippy --all-targets -- -D warnings
nix build
```
