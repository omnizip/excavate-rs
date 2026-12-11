//! Format detection for the Microsoft compression family.
//!
//! Signatures mirror the Ruby cabriolet `FormatDetector`:
//! `MSCF` (CAB), `ITSF` (CHM), `KWAJ`, `SZDD` (two magic variants),
//! `ITOLITLS` (LIT), `ISc(` (InstallShield), `\x3F\x5F`/`\x4C\x4E` (HLP).

use crate::error::{Error, Result};

/// The formats this crate recognises by magic bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    /// Microsoft cabinet (`MSCF`).
    Cab,
    /// Compiled HTML Help (`ITSF`).
    Chm,
    /// Windows Help (`\x3F\x5F` or `\x4C\x4E` prefix).
    Hlp,
    /// Compressed KWAJ file.
    Kwaj,
    /// Compressed SZDD file.
    Szdd,
    /// Microsoft Reader / LIT ebook (`ITOLITLS`).
    Lit,
    /// Offline Address Book patch or container.
    Oab,
    /// InstallShield header (`ISc(`).
    InstallShield,
}

/// Slices that must be present at a known offset for a format.
const SIGNATURES: &[(usize, &[u8], Format)] = &[
    (0, b"MSCF\x00\x00\x00\x00", Format::Cab),
    (0, b"ITSF", Format::Chm),
    (0, b"KWAJ", Format::Kwaj),
    (0, b"SZDD", Format::Szdd),
    (0, b"\x88\xF0\x27\x00", Format::Szdd),
    (0, b"ITOLITLS", Format::Lit),
    (0, b"ISc(", Format::InstallShield),
    (0, b"\x3F\x5F", Format::Hlp),
    (0, b"\x4C\x4E", Format::Hlp),
];

/// Detect the format of `data` (at least 8 bytes are consulted).
pub fn detect_bytes(data: &[u8]) -> Option<Format> {
    SIGNATURES
        .iter()
        .find(|(offset, magic, _)| {
            data.len() >= offset + magic.len() && &data[*offset..offset + magic.len()] == *magic
        })
        .map(|(_, _, format)| *format)
}

/// Detect the format of a file on disk.
pub fn detect_path(path: impl AsRef<std::path::Path>) -> Result<Format> {
    let data = std::fs::read(path.as_ref())?;
    detect_bytes(&data).ok_or(Error::InvalidSignature {
        expected: "MSCF | ITSF | KWAJ | SZDD | ITOLITLS | ISc( | HLP".to_string(),
        got: data
            .get(..8)
            .map(|b| format!("{b:x?}"))
            .unwrap_or_else(|| "empty".to_string()),
    })
}
