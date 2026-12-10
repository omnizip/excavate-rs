//! Single-level archive extraction: the Rust port of the Ruby
//! excavate `Archive#extract` (non-recursive) flow.
//!
//! Mirrors the Ruby extractor registry: gzip/xz decompress and chain
//! into the inner format (raw fallback named after the source file);
//! container formats (zip/tar/cpio/ole/xar) list entries at the root;
//! rpm writes its raw payload under the `{base}.{format}.{ext}` rule;
//! cab extracts directly or, for self-extracting executables, via the
//! embedded-cabinet search. Nested archive entries stay as raw leaf
//! files, exactly like the Ruby single-level flow.

use crate::detect_bytes;
use crate::error::{Error, Result};

/// Maximum composite-chain depth (gz/xz wrapping), bounding hostile
/// inputs.
pub const MAX_DEPTH: usize = 16;

/// One extracted file: `path` relative to the extraction root
/// (`/`-separated) and its decoded content.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedFile {
    pub path: String,
    pub content: Vec<u8>,
}

/// Extract `data` (whose file name is `source_name`) into `out`, once.
/// Nested archive entries stay as raw leaf files.
pub fn extract_once(
    data: &[u8],
    source_name: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("composite chain exceeds {MAX_DEPTH}"),
        )));
    }
    match detect_bytes(data) {
        Some("gzip") => {
            let mut decoder = flate2::read::GzDecoder::new(data);
            let mut inner = Vec::new();
            std::io::Read::read_to_end(&mut decoder, &mut inner)?;
            extract_inner(&inner, source_name, depth + 1, out)
        }
        Some("xz") => {
            let inner = omnizip_lzma::xz_container::xz_decompress(data).map_err(|e| {
                Error::Io(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("xz: {e}"),
                ))
            })?;
            extract_inner(&inner, source_name, depth + 1, out)
        }
        Some("zip") => extract_entries(omnizip_zip::ZipReader::from_bytes(data)?, out),
        Some("tar") => extract_entries(omnizip_tar::TarReader::from_bytes(data)?, out),
        Some("cpio") => extract_entries(omnizip_cpio::CpioReader::from_bytes(data)?, out),
        Some("xar") => {
            let before = out.len();
            extract_entries(omnizip_xar::reader::XarReader::from_bytes(data)?, out)?;
            // Ruby XarExtractor renames every extracted "Payload" file
            // to "Payload.cpio.gz" after extraction.
            for file in &mut out[before..] {
                if file.path.rsplit('/').next() == Some("Payload") {
                    file.path.push_str(".cpio.gz");
                }
            }
            Ok(())
        }
        Some("ole") => extract_ole(data, out),
        Some("rpm") => extract_rpm(data, source_name, out),
        Some("cab") => extract_cab_data(data, out),
        // Ruby `SevenZipExtractor` handles both: a plain 7z parses at
        // offset zero, a self-extracting executable is located through
        // the embedded-signature scan, and older Microsoft cab-SFX
        // toolchains fall back to the cab search (NestedCabFallback).
        Some("seven_zip" | "exe") => extract_seven_zip_or_cab(data, out),
        _ => Err(Error::UnknownArchive {
            path: source_name.to_string(),
        }),
    }
}

/// Ruby `Extractor#extract_inner`: the decompressed data is extracted
/// again when its format has an extractor, or written raw under the
/// source's basename minus its last extension.
fn extract_inner(
    data: &[u8],
    source_name: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    match detect_bytes(data) {
        Some("gzip") | Some("xz") | Some("zip") | Some("tar") | Some("cpio") | Some("xar")
        | Some("ole") | Some("rpm") | Some("cab") | Some("seven_zip") | Some("exe") => {
            extract_once(data, source_name, depth, out)
        }
        _ => {
            let base = source_name.rsplit_once('.').map_or(source_name, |(b, _)| b);
            out.push(ExtractedFile {
                path: base.to_string(),
                content: data.to_vec(),
            });
            Ok(())
        }
    }
}

/// Reject path traversal and absolute components; join with `/`.
fn join_path(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.split('/').any(|seg| seg == "..") || name.contains(':') {
        return None;
    }
    Some(name)
}

fn is_dir_entry(kind: &omnizip_archive_core::EntryKind) -> bool {
    kind == &omnizip_archive_core::EntryKind::Directory
}

fn extract_entries<R: omnizip_archive_core::ArchiveReader>(
    mut reader: R,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let entries = omnizip_archive_core::ArchiveReader::entries(&mut reader)?;
    for (i, entry) in entries.iter().enumerate() {
        if is_dir_entry(&entry.kind) {
            continue;
        }
        let Some(full) = join_path(&entry.name) else {
            continue;
        };
        let content = omnizip_archive_core::ArchiveReader::read_entry(&mut reader, i)?;
        out.push(ExtractedFile {
            path: full,
            content,
        });
    }
    Ok(())
}

fn extract_ole(data: &[u8], out: &mut Vec<ExtractedFile>) -> Result<()> {
    let reader = omnizip_ole::reader::OleReader::from_bytes(data)?;
    for (name, _is_dir, _size) in reader.stream_paths() {
        let content = reader.read_stream(&name)?;
        let Some(full) = join_path(name.trim_start_matches('/')) else {
            continue;
        };
        out.push(ExtractedFile {
            path: full,
            content,
        });
    }
    Ok(())
}

/// Ruby `RpmExtractor`: the raw payload under
/// `{basename}.{payloadformat}.{compression_ext}` (defaults cpio/gz;
/// "gzip" compresses to the "gz" extension).
fn extract_rpm(data: &[u8], source_name: &str, out: &mut Vec<ExtractedFile>) -> Result<()> {
    let reader = omnizip_rpm::reader::RpmReader::from_bytes(data)?;
    let base = source_name.rsplit_once('.').map_or(source_name, |(b, _)| b);
    let compressor = reader.payload_compressor();
    let ext = if compressor == "gzip" {
        "gz"
    } else {
        compressor.as_str()
    };
    out.push(ExtractedFile {
        path: format!("{base}.cpio.{ext}"),
        content: reader.raw_payload().to_vec(),
    });
    Ok(())
}

/// Ruby `CabExtractor`: search for an embedded cabinet first
/// (self-extracting archives), then parse directly.
fn extract_cab_data(data: &[u8], out: &mut Vec<ExtractedFile>) -> Result<()> {
    let mut cabinets = cabriolet::Cabinet::search(data);
    if cabinets.is_empty() {
        cabinets.push(cabriolet::Cabinet::parse(data.to_vec()).map_err(cab_error)?);
    }
    for cabinet in &cabinets {
        extract_cabinet(cabinet, out)?;
    }
    Ok(())
}

/// Ruby `SevenZipExtractor` (handles `seven_zip` and `exe`): extract
/// the 7z at the first embedded signature (offset zero for plain
/// archives), falling back to the cab search for cab-based SFX
/// executables. Signature-less data with neither payload surfaces as
/// an unknown archive.
fn extract_seven_zip_or_cab(data: &[u8], out: &mut Vec<ExtractedFile>) -> Result<()> {
    let mut seven_zip_error = None;
    if let Some(pos) = seven_zip_signature_offset(data) {
        match extract_entries(
            omnizip_sevenzip::reader::SevenZipReader::from_bytes(&data[pos..])?,
            out,
        ) {
            Ok(()) => return Ok(()),
            Err(e) => seven_zip_error = Some(e),
        }
    }
    let cabinets = cabriolet::Cabinet::search(data);
    if cabinets.is_empty() {
        return Err(seven_zip_error.unwrap_or(Error::UnknownArchive {
            path: "7z or embedded cab payload".to_string(),
        }));
    }
    for cabinet in &cabinets {
        extract_cabinet(cabinet, out)?;
    }
    Ok(())
}

/// Byte position of the first 7z signature header, if present.
fn seven_zip_signature_offset(data: &[u8]) -> Option<usize> {
    const SIGNATURE: [u8; 6] = [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
    (0..data.len().saturating_sub(SIGNATURE.len()))
        .find(|&i| data[i..i + SIGNATURE.len()] == SIGNATURE)
}

fn extract_cabinet(cabinet: &cabriolet::Cabinet, out: &mut Vec<ExtractedFile>) -> Result<()> {
    for folder_idx in 0..cabinet.folders.len() {
        let stream = cabinet.folder_stream(folder_idx).map_err(cab_error)?;
        for file in cabinet
            .files
            .iter()
            // Resolved folder links: continuation files land in the
            // folder their member cabinet points at.
            .filter(|f| usize::from(f.folder) == folder_idx)
        {
            let Some(full) = join_path(&file.name) else {
                continue;
            };
            let start = usize::try_from(file.folder_offset).unwrap_or(usize::MAX);
            let size = usize::try_from(file.size).unwrap_or(0);
            // Continuation files carry their full declared size but only
            // their member-local slice of data lives in this cabinet.
            let Some(content) = stream
                .get(start..start.saturating_add(size))
                .map(<[u8]>::to_vec)
            else {
                continue;
            };
            out.push(ExtractedFile {
                path: full,
                content,
            });
        }
    }
    Ok(())
}

fn cab_error(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("cab: {e}"),
    ))
}
