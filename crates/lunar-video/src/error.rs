use thiserror::Error;

/// Video errors for RTSP and UDP pipelines.
#[derive(Debug, Error)]
pub enum VideoError {
    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    #[error("failed to bind UDP socket: {0}")]
    BindFailed(String),

    #[error("RTSP error: {0}")]
    Rtsp(String),

    #[error("no video stream found in stream source")]
    NoVideoStream,

    #[error("stream disconnected: {0}")]
    Disconnected(String),

    #[error("stream stopped")]
    Stopped,
}
