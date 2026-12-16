#ifndef EAMM_CAPTURE_FFI_H
#define EAMM_CAPTURE_FFI_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CaptureEngineHandle CaptureEngineHandle;
typedef struct CaptureImageHandle CaptureImageHandle;

typedef struct {
    CaptureImageHandle* handle;
    const uint8_t* data;
    uint32_t width;
    uint32_t height;
    uint32_t stride;
} CaptureFrameView;

void capture_init_logging(void);
void capture_string_free(char* ptr);

CaptureEngineHandle* capture_engine_create(char** err_out);
void capture_engine_destroy(CaptureEngineHandle* engine);

int32_t capture_freeze_all(CaptureEngineHandle* engine, char** err_out);
char* capture_outputs_json(CaptureEngineHandle* engine);
char* capture_windows_json(CaptureEngineHandle* engine);
char* capture_theme_json(CaptureEngineHandle* engine);
char* capture_reload_theme_json(CaptureEngineHandle* engine);

/* Zero-copy view of the frozen RGBA8 buffer for `output_name` (or fallback). */
int32_t capture_get_frozen_frame(
    CaptureEngineHandle* engine,
    const char* output_name,
    CaptureFrameView* out_view
);
void capture_image_handle_release(CaptureImageHandle* handle);

/* Crop in physical pixel coordinates of `output_name` and copy PNG to Wayland clipboard. */
int32_t capture_crop_and_copy(
    CaptureEngineHandle* engine,
    const char* output_name,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height,
    char** err_out
);

/* Crop in physical pixel coordinates and save atomically as PNG; returns saved path (free with capture_string_free). */
char* capture_crop_and_save(
    CaptureEngineHandle* engine,
    const char* output_name,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height,
    char** err_out
);

/* Headless direct fullscreen capture (save + copy); returns saved path. */
char* capture_fullscreen_direct(CaptureEngineHandle* engine, char** err_out);

/* 1:1 Native Resolution Editor FFI */
int32_t capture_open_editor_from_crop(
    CaptureEngineHandle* engine,
    const char* output_name,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height,
    char** err_out
);
int32_t capture_get_editor_frame(CaptureEngineHandle* engine, CaptureFrameView* out_view);
char* capture_editor_state_json(CaptureEngineHandle* engine);
int32_t capture_editor_add_annotation(CaptureEngineHandle* engine, const char* json, char** err_out);
int32_t capture_editor_undo(CaptureEngineHandle* engine);
int32_t capture_editor_redo(CaptureEngineHandle* engine);
int32_t capture_editor_clear(CaptureEngineHandle* engine);
int32_t capture_editor_set_polish(CaptureEngineHandle* engine, const char* json, char** err_out);
int32_t capture_editor_copy(CaptureEngineHandle* engine, char** err_out);
char* capture_editor_save(CaptureEngineHandle* engine, const char* format, char** err_out);

/* Image File Editor (eamm-capture edit <path> / Vium integration) */
int32_t capture_open_editor_from_file(CaptureEngineHandle* engine, const char* file_path, char** err_out);
int32_t capture_editor_rotate_90(CaptureEngineHandle* engine, char** err_out);
int32_t capture_editor_flip_h(CaptureEngineHandle* engine, char** err_out);
int32_t capture_editor_crop_norm(CaptureEngineHandle* engine, float nx, float ny, float nw, float nh, char** err_out);
char* capture_editor_save_overwrite(CaptureEngineHandle* engine, char** err_out);

/* OCR & Screen Recording */
char* capture_crop_and_ocr(
    CaptureEngineHandle* engine,
    const char* output_name,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height,
    char** err_out
);
char* capture_editor_ocr(CaptureEngineHandle* engine, char** err_out);
int32_t capture_start_recording(CaptureEngineHandle* engine, const char* req_json, char** err_out);
char* capture_run_record_worker(CaptureEngineHandle* engine, const char* req_json, char** err_out);
int32_t capture_stop_recording(CaptureEngineHandle* engine, char** err_out);

#ifdef __cplusplus
}
#endif

#endif /* EAMM_CAPTURE_FFI_H */
