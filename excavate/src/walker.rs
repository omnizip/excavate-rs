//! Recursive nested-archive extraction: the Rust port of the Ruby
//! excavate `Archive#extract(recursive_packages: true)` flow.
//!
//! Detection → extraction → replace-with-contents → recursion, with a
//! depth cap and path-traversal guards. Unsupported nested formats stay
//! as raw leaf files.

use crate::detect_bytes;
use crate::error::{Error, Result};

/// Maximum nesting depth (bounded work on hostile inputs).
pub const MAX_DEPTH: usize = 16;

/// One extracted leaf file: `path` relative to the extraction root
/// (`/`-separated) and its decoded content.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedFile {
    pub path: String,
    pub content: Vec<u8>,
}

/// Extract `data` recursively. `prefix` is the path the archive itself
/// occupies in the tree (empty at the root); nested archives are replaced
/// by directories of their contents.
pub fn extract_recursive(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("nesting depth exceeds {MAX_DEPTH}"),
        )));
    }
    match detect_bytes(data) {
        Some("zip") => extract_zip(data, prefix, depth, out)?,
        Some("tar") => extract_tar(data, prefix, depth, out)?,
        Some("gzip") => extract_gzip(data, prefix, depth, out)?,
        Some("cab") => extract_cab(data, prefix, depth, out)?,
        Some("ole") => extract_ole(data, prefix, depth, out)?,
        _ => {
            out.push(ExtractedFile {
                path: prefix.to_string(),
                content: data.to_vec(),
            });
        }
    }
    Ok(())
}

/// Reject path traversal and absolute components; join with `/`.
fn join_path(prefix: &str, name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.split('/').any(|seg| seg == "..") || name.contains(':') {
        return None;
    }
    Some(if prefix.is_empty() {
        name
    } else {
        format!("{prefix}/{name}")
    })
}

fn is_dir_entry(kind: &omnizip_archive_core::EntryKind) -> bool {
    kind == &omnizip_archive_core::EntryKind::Directory
}

fn extract_zip(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let mut reader = omnizip_zip::ZipReader::from_bytes(data)?;
    let entries = omnizip_archive_core::ArchiveReader::entries(&mut reader)?;
    for (i, entry) in entries.iter().enumerate() {
        if is_dir_entry(&entry.kind) {
            continue;
        }
        let Some(full) = join_path(prefix, &entry.name) else {
            continue;
        };
        let content = omnizip_archive_core::ArchiveReader::read_entry(&mut reader, i)?;
        dispatch_entry(&full, &content, depth, out)?;
    }
    Ok(())
}

fn extract_tar(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let mut reader = omnizip_tar::TarReader::from_bytes(data)?;
    let entries = omnizip_archive_core::ArchiveReader::entries(&mut reader)?;
    for (i, entry) in entries.iter().enumerate() {
        if is_dir_entry(&entry.kind) {
            continue;
        }
        let Some(full) = join_path(prefix, &entry.name) else {
            continue;
        };
        let content = omnizip_archive_core::ArchiveReader::read_entry(&mut reader, i)?;
        dispatch_entry(&full, &content, depth, out)?;
    }
    Ok(())
}

fn extract_gzip(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let mut decoder = flate2::read::MultiGzDecoder::new(data);
    let mut inner = Vec::new();
    std::io::Read::read_to_end(&mut decoder, &mut inner)?;
    // The inflated content replaces the .gz file in the tree.
    let inner_prefix = prefix.strip_suffix(".gz").unwrap_or(prefix);
    extract_recursive(&inner, inner_prefix, depth + 1, out)
}

fn extract_cab(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let cabinet = cabriolet::Cabinet::parse(data.to_vec()).map_err(|e| {
        Error::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("cab: {e}"),
        ))
    })?;
    for folder_idx in 0..cabinet.folders.len() {
        let stream = cabinet.folder_stream(folder_idx).map_err(cab_error)?;
        for file in cabinet
            .files
            .iter()
            .filter(|f| usize::from(f.folder_index) == folder_idx)
        {
            let Some(full) = join_path(prefix, file.name.replace('\\', "/").as_str()) else {
                continue;
            };
            let start = usize::try_from(file.folder_offset).unwrap_or(usize::MAX);
            let size = usize::try_from(file.size).unwrap_or(0);
            let Some(content) = stream
                .get(start..start.saturating_add(size))
                .map(|s| s.to_vec())
            else {
                continue;
            };
            dispatch_entry(&full, &content, depth, out)?;
        }
    }
    Ok(())
}

fn extract_ole(
    data: &[u8],
    prefix: &str,
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    let reader = omnizip_ole::reader::OleReader::from_bytes(data)?;
    for (name, _is_dir, _size) in reader.stream_paths() {
        let content = reader.read_stream(&name)?;
        let Some(full) = join_path(prefix, name.trim_start_matches('/')) else {
            continue;
        };
        dispatch_entry(&full, &content, depth, out)?;
    }
    Ok(())
}

fn cab_error(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        format!("cab: {e}"),
    ))
}

fn dispatch_entry(
    full: &str,
    content: &[u8],
    depth: usize,
    out: &mut Vec<ExtractedFile>,
) -> Result<()> {
    if detect_bytes(content).is_some() {
        // Nested archive: its contents replace the archive entry.
        let nested_prefix = format!("{full}.dir");
        extract_recursive(content, &nested_prefix, depth + 1, out)?;
    } else {
        out.push(ExtractedFile {
            path: full.to_string(),
            content: content.to_vec(),
        });
    }
    Ok(())
}
