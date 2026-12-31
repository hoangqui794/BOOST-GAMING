use serde::Serialize;
use thiserror::Error;

/// Public error type serialized safely across the Tauri IPC boundary.
/// Internal OS paths and raw stack traces are intentionally normalized.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("{0}")]
    InvalidInput(String),

    #[error("Blocked by security policy: {0}")]
    PolicyBlocked(String),

    #[error("Game đang chạy. Hãy thoát game rồi áp dụng lại.")]
    GameRunning,

    #[error("Cần quyền Admin. Bấm \"Mở lại bằng quyền Admin\" rồi thử lại.")]
    ElevationRequired,

    #[error("Bạn chưa cho phép quyền Admin nên app vẫn chạy như cũ.")]
    ElevationDeclined,

    #[error("Database error")]
    Database(#[from] rusqlite::Error),

    #[error("I/O error: {0}")]
    Io(String),

    #[error("System command failed: {0}")]
    Command(String),

    #[error("Feature is only available on Windows.")]
    UnsupportedPlatform,

    #[error("Internal state lock error")]
    StateLock,
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.kind().to_string())
    }
}

#[derive(Debug, Serialize)]
pub struct SerializedError {
    pub code: &'static str,
    pub message: String,
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let code = match self {
            AppError::InvalidInput(_) => "INVALID_INPUT",
            AppError::PolicyBlocked(_) => "POLICY_BLOCKED",
            AppError::GameRunning => "GAME_RUNNING",
            AppError::ElevationRequired => "ELEVATION_REQUIRED",
            AppError::ElevationDeclined => "ELEVATION_DECLINED",
            AppError::Database(_) => "DATABASE_ERROR",
            AppError::Io(_) => "IO_ERROR",
            AppError::Command(_) => "COMMAND_FAILED",
            AppError::UnsupportedPlatform => "UNSUPPORTED_PLATFORM",
            AppError::StateLock => "STATE_LOCK",
        };
        SerializedError {
            code,
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;
