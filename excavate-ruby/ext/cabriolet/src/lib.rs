//! Rust port of cabriolet — Microsoft CAB (none/MSZIP/LZX/Quantum/LZSS),
//! CHM, HLP, LIT, KWAJ, SZDD, OAB, InstallShield.
//!
//! The Ruby cabriolet gem is the algorithmic reference; every module here
//! is a translation of the corresponding Ruby file, gated by the
//! differential harness (Ruby ↔ Rust byte-identical output).

pub mod cab;
pub mod detect;
pub mod error;
pub mod huffman;

pub use cab::{Cabinet, File, Folder};
pub use detect::{detect_bytes, detect_path, Format};
pub use error::{Error, Result};
