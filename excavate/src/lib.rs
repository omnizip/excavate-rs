//! Rust port of excavate — recursive nested-archive extraction.
//!
//! Detection → extraction → replace-with-contents → recursion, with the
//! nested-CAB fallback for self-extracting executables. Extractors for
//! CAB/MSI delegate to the cabriolet and omnizip-msi crates.

pub mod detect;
pub mod error;
pub mod walker;

pub use detect::detect_bytes;
pub use error::{Error, Result};
