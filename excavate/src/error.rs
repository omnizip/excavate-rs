//! Error types for the excavate crate.

use thiserror::Error;

/// Errors raised while recursively extracting nested archives.
#[derive(Debug, Error)]
pub enum Error {
    /// The target directory already exists.
    #[error("target exists: {path}")]
    TargetExists { path: String },

    /// The target directory is not empty.
    #[error("target not empty: {path}")]
    TargetNotEmpty { path: String },

    /// The archive could not be recognised.
    #[error("unknown archive: {path}")]
    UnknownArchive { path: String },

    /// A nested archive failed and has no fallback.
    #[error("extraction failed for {path}: {source}")]
    Extract {
        path: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Filesystem access failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// Error from an underlying archive reader (zip/tar/ole).
    #[error(transparent)]
    Archive(#[from] omnizip_archive_core::ArchiveError),
}

/// Convenience alias for results in this crate.
pub type Result<T> = std::result::Result<T, Error>;
