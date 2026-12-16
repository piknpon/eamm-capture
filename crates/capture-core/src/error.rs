use thiserror::Error;

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Capture backend error: {0}")]
    Backend(String),

    #[error("Invalid capture region: {0}")]
    InvalidRegion(String),

    #[error("PNG encoding error: {0}")]
    Png(String),

    #[error("No frozen frame available")]
    NoFrame,
}

pub type CaptureResult<T> = Result<T, CaptureError>;
