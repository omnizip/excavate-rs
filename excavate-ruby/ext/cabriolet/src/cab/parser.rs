//! CAB parser and extractor, matching the Ruby cabriolet parser exactly.
//!
//! Header layout note: the Ruby CFHeader record is 36 bytes — a 4-byte
//! `MSCF` signature followed by `reserved1` (4), `cabinet_size` (4),
//! `reserved2` (4), `files_offset` (4), `reserved3` (4), versions (2),
//! counts/flags/set/id (8). The semantic fields (files_offset, folder
//! and file counts, flags) sit at the same byte positions as the MS
//! cabinet spec's, so both real cabinets and Ruby-writer cabinets parse.
//! The spec's 8-byte signature prefix and `numFiles` u32 are never read.

use crate::cab::structures::{self, CompressionMethod, File, Folder};
use crate::error::{Error, Result};

/// A parsed cabinet: header fields, folders, and file records.
#[derive(Debug, Clone)]
pub struct Cabinet {
    /// `cbCabinet`: total size of this cabinet in bytes.
    pub cabinet_size: u32,
    /// `setID`: identifier shared across a multi-cabinet set.
    pub set_id: u16,
    /// `cabinetIndex`: index within the set.
    pub cabinet_index: u16,
    /// Folder records in declaration order.
    pub folders: Vec<Folder>,
    /// File records in declaration order.
    pub files: Vec<File>,
    /// Extra bytes between each CFDATA size field and its payload
    /// (header-level `dataReserve`).
    pub data_resv: u16,
    /// Raw bytes of the cabinet (all parsing and extraction read from here).
    pub data: Vec<u8>,
}

impl Cabinet {
    /// Parse a cabinet from its bytes.
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        if data.len() < structures::CFHEADER_SIZE {
            return Err(Error::UnexpectedEof { what: "CFHEADER" });
        }
        if data[0..4] != structures::SIGNATURE {
            return Err(Error::InvalidSignature {
                expected: "MSCF".to_string(),
                got: data
                    .get(..4)
                    .map(|b| format!("{b:02X?}"))
                    .unwrap_or_default(),
            });
        }

        let u16le = |off: usize| -> Result<u16> {
            data.get(off..off + 2)
                .map(|b| u16::from_le_bytes(b.try_into().expect("2 bytes")))
                .ok_or(Error::UnexpectedEof {
                    what: "CFHEADER field",
                })
        };
        let u32le = |off: usize| -> Result<u32> {
            data.get(off..off + 4)
                .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
                .ok_or(Error::UnexpectedEof {
                    what: "CFHEADER field",
                })
        };

        let cabinet_size = u32le(8)?;
        let folders_count = u16le(26)? as usize;
        let files_count = u16le(28)? as usize;
        let header_flags = u16le(30)?;
        let set_id = u16le(32)?;
        let cabinet_index = u16le(34)?;

        // Ruby validate_header.
        if folders_count == 0 {
            return Err(Error::InvalidField {
                field: "CFHEADER folder count",
                value: 0,
            });
        }
        if files_count == 0 {
            return Err(Error::InvalidField {
                field: "CFHEADER file count",
                value: 0,
            });
        }

        let mut offset = structures::CFHEADER_SIZE;
        let mut folder_resv: u16 = 0;
        let mut data_resv: u16 = 0;
        if header_flags & structures::flags::RESERVE_PRESENT != 0 {
            if offset + 4 > data.len() {
                return Err(Error::UnexpectedEof {
                    what: "CFHEADER reserve block",
                });
            }
            let header_resv = u16le(offset)? as usize;
            // Ruby reads the folder/data reserves as single bytes (the
            // spec's u16 data-reserve is truncated to one byte there).
            folder_resv = u16::from(data[offset + 2]);
            data_resv = u16::from(data[offset + 3]);
            offset += 4 + header_resv;
        }

        // Linked-cabinet names, when the flags say they are present: the
        // first string of each pair must be non-empty.
        if header_flags & structures::flags::PREV_CABINET != 0 {
            let _ = Self::read_string(&data, &mut offset, false)?;
            let _ = Self::read_string(&data, &mut offset, true)?;
        }
        if header_flags & structures::flags::NEXT_CABINET != 0 {
            let _ = Self::read_string(&data, &mut offset, false)?;
            let _ = Self::read_string(&data, &mut offset, true)?;
        }

        // Folder records: CFFOLDER (8 bytes) + per-folder reserve bytes.
        let mut folders = Vec::with_capacity(folders_count);
        let mut folder_record = offset;
        for _ in 0..folders_count {
            if folder_record + structures::CFFOLDER_SIZE > data.len() {
                return Err(Error::UnexpectedEof {
                    what: "CFFOLDER record",
                });
            }
            let data_start = u32le(folder_record)?;
            let data_blocks = u16le(folder_record + 4)?;
            let type_compress = u16le(folder_record + 6)?;
            folders.push(Folder {
                data_start,
                data_blocks,
                type_compress,
                method: CompressionMethod::from_type_compress(type_compress),
                level: CompressionMethod::level_from_type_compress(type_compress),
            });
            folder_record += structures::CFFOLDER_SIZE + usize::from(folder_resv);
        }

        // File records follow the folder records (the header's
        // files_offset field is informational and is not consulted,
        // mirroring the Ruby parser).
        let mut files = Vec::with_capacity(files_count);
        let mut file_record = folder_record;
        for _ in 0..files_count {
            if file_record + structures::CFFILE_SIZE > data.len() {
                return Err(Error::UnexpectedEof {
                    what: "CFFILE record",
                });
            }
            let size = u32le(file_record)?;
            let folder_offset = u32le(file_record + 4)?;
            let folder_index = u16le(file_record + 8)?;
            let date = u16le(file_record + 10)?;
            let time = u16le(file_record + 12)?;
            let attributes = u16le(file_record + 14)?;

            let name_start = file_record + structures::CFFILE_SIZE;
            let name_len =
                data[name_start..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(Error::UnexpectedEof {
                        what: "CFFILE name",
                    })?;
            let name =
                String::from_utf8_lossy(&data[name_start..name_start + name_len]).into_owned();
            let folder = Self::resolve_folder_index(folder_index, folders.len())?;
            files.push(File {
                size,
                folder_offset,
                folder_index,
                folder,
                date,
                time,
                attributes,
                name,
            });
            file_record = name_start + name_len + 1;
        }

        Ok(Self {
            cabinet_size,
            set_id,
            cabinet_index,
            folders,
            files,
            data_resv,
            data,
        })
    }

    /// Ruby `link_file_to_folder`: continuation markers resolve to the
    /// first (`0xFFFD`) or last (`0xFFFE`/`0xFFFF`) folder; anything
    /// else must be a real folder index.
    fn resolve_folder_index(index: u16, folder_count: usize) -> Result<u16> {
        const CONTINUED_FROM_PREV: u16 = 0xFFFD;
        const CONTINUED_TO_NEXT: u16 = 0xFFFE;
        const CONTINUED_PREV_AND_NEXT: u16 = 0xFFFF;
        match index {
            CONTINUED_FROM_PREV => Ok(0),
            CONTINUED_TO_NEXT | CONTINUED_PREV_AND_NEXT => Ok((folder_count - 1) as u16),
            _ if usize::from(index) < folder_count => Ok(index),
            _ => Err(Error::InvalidField {
                field: "CFFILE folder_index",
                value: u32::from(index),
            }),
        }
    }

    fn u16le_at(data: &[u8], off: usize) -> Result<u16> {
        data.get(off..off + 2)
            .map(|b| u16::from_le_bytes(b.try_into().expect("2 bytes")))
            .ok_or(Error::UnexpectedEof {
                what: "CFDATA field",
            })
    }

    /// Split a folder into its raw CFDATA payloads (framing only).
    ///
    /// CFDATA: 4-byte checksum, 1 reserved byte, u16 compressed size,
    /// optional data-reserve bytes, payload.
    pub fn folder_blocks(&self, folder_index: usize) -> Result<Vec<Vec<u8>>> {
        let folder = self.folders.get(folder_index).ok_or(Error::OutOfRange {
            kind: "folder",
            index: folder_index,
            count: self.folders.len(),
        })?;

        let mut offset = folder.data_start as usize;
        let mut blocks = Vec::with_capacity(folder.data_blocks as usize);
        for _ in 0..folder.data_blocks {
            if offset + structures::CFDATA_SIZE > self.data.len() {
                return Err(Error::UnexpectedEof {
                    what: "CFDATA header",
                });
            }
            let compressed_size = Self::u16le_at(&self.data, offset + 4)?;
            let payload_start = offset + structures::CFDATA_SIZE + usize::from(self.data_resv);
            let payload = self
                .data
                .get(payload_start..payload_start + usize::from(compressed_size))
                .ok_or(Error::UnexpectedEof {
                    what: "CFDATA payload",
                })?
                .to_vec();
            blocks.push(payload);
            offset = payload_start + usize::from(compressed_size);
        }
        Ok(blocks)
    }

    /// Decompress and return the full folder stream (all data blocks
    /// concatenated).
    pub fn folder_stream(&self, folder_index: usize) -> Result<Vec<u8>> {
        let folder = self.folders.get(folder_index).ok_or(Error::OutOfRange {
            kind: "folder",
            index: folder_index,
            count: self.folders.len(),
        })?;

        let payloads = self.folder_blocks(folder_index)?;
        let window_bits = u32::from((folder.type_compress >> 8) & 0x1F);
        let output_length = self
            .files
            .iter()
            .filter(|f| usize::from(f.folder_index) == folder_index)
            .map(|f| f.folder_offset as usize + f.size as usize)
            .max()
            .unwrap_or(0);
        match folder.method {
            CompressionMethod::None => Ok(payloads.into_iter().flatten().collect()),
            CompressionMethod::MsZip => {
                let refs: Vec<&[u8]> = payloads.iter().map(|p| p.as_slice()).collect();
                super::mszip::decode_folder(&refs)
            }
            CompressionMethod::Lzx => {
                let concatenated = payloads.concat();
                let mut decoder = super::lzx::LzxDecoder::new(
                    &concatenated,
                    window_bits,
                    0,
                    output_length,
                    false,
                )?;
                decoder.decode_folder()
            }
            CompressionMethod::Quantum => {
                let concatenated = payloads.concat();
                let mut decoder = super::quantum::QuantumDecoder::new(&concatenated, window_bits)?;
                decoder.decode_folder(output_length)
            }
            CompressionMethod::Unknown(code) => Err(Error::UnsupportedMethod {
                method: "unknown",
                code,
            }),
        }
    }

    /// Read a NUL-terminated string at `offset`, advancing past the NUL.
    /// With `permit_empty` false, a zero-length string is an error.
    fn read_string(data: &[u8], offset: &mut usize, permit_empty: bool) -> Result<String> {
        let rest = data.get(*offset..).ok_or(Error::UnexpectedEof {
            what: "cabinet string",
        })?;
        let len = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(Error::UnexpectedEof {
                what: "cabinet string terminator",
            })?;
        if len == 0 && !permit_empty {
            return Err(Error::InvalidField {
                field: "empty cabinet string",
                value: 0,
            });
        }
        let s = String::from_utf8_lossy(&rest[..len]).into_owned();
        *offset += len + 1;
        Ok(s)
    }

    /// Extract one file by record index: slice the folder stream.
    pub fn extract_file(&self, index: usize) -> Result<Vec<u8>> {
        let file = self.files.get(index).ok_or(Error::OutOfRange {
            kind: "file",
            index,
            count: self.files.len(),
        })?;
        let stream = self.folder_stream(file.folder as usize)?;
        let start = file.folder_offset as usize;
        let end = start
            .checked_add(file.size as usize)
            .ok_or(Error::InvalidField {
                field: "folder_offset + size",
                value: file.size,
            })?;
        stream
            .get(start..end)
            .map(<[u8]>::to_vec)
            .ok_or(Error::UnexpectedEof {
                what: "file data inside folder stream",
            })
    }

    /// Ruby `append`: link `next` onto the end of this cabinet.
    ///
    /// Ruby never populates the folder merge markers, so the merge is a
    /// concatenation: folders and files of `next` follow this cabinet's,
    /// with `next`'s folder data rebased into this cabinet's buffer and
    /// file folder links rebased past this cabinet's folders (Ruby links
    /// folder objects, which move-semantics gives us for free; circular
    /// and self merges cannot be expressed with owned values).
    pub fn append(self, next: Cabinet) -> Result<Self> {
        Self::merge(self, next)
    }

    /// Ruby `prepend`: link `prev` in front of this cabinet.
    pub fn prepend(self, prev: Cabinet) -> Result<Self> {
        Self::merge(prev, self)
    }

    fn merge(mut left: Cabinet, mut right: Cabinet) -> Result<Self> {
        let base = u32::try_from(left.data.len()).map_err(|_| Error::InvalidField {
            field: "merged cabinet size",
            value: left.data.len() as u32,
        })?;
        let folder_base = left.folders.len();
        for folder in &mut right.folders {
            folder.data_start = folder
                .data_start
                .checked_add(base)
                .ok_or(Error::InvalidField {
                    field: "folder data_start after merge",
                    value: folder.data_start,
                })?;
        }
        for file in &mut right.files {
            let resolved = usize::from(file.folder) + folder_base;
            file.folder = u16::try_from(resolved).map_err(|_| Error::InvalidField {
                field: "file folder link after merge",
                value: resolved as u32,
            })?;
        }
        left.data.extend_from_slice(&right.data);
        left.folders.append(&mut right.folders);
        left.files.append(&mut right.files);
        Ok(left)
    }

    /// Ruby `search`: every embedded cabinet in `data`, in file order.
    ///
    /// Scans for `MSCF` signatures and keeps those that parse; a false
    /// signature is skipped (four bytes past it). Advance goes by the
    /// cabinet's own `cbCabinet` (never less than the signature width,
    /// which a zero-length header would otherwise loop on). The Ruby
    /// implementation's truncation/false-cabinet and InstallShield
    /// warnings are diagnostics and are not produced.
    pub fn search(data: &[u8]) -> Vec<Self> {
        const SIGNATURE: &[u8; 4] = b"MSCF";
        let mut cabinets = Vec::new();
        let mut offset = 0usize;
        while offset + SIGNATURE.len() <= data.len() {
            if &data[offset..offset + SIGNATURE.len()] == SIGNATURE {
                if let Ok(cabinet) = Self::parse(data[offset..].to_vec()) {
                    let advance = (cabinet.cabinet_size as usize).max(SIGNATURE.len());
                    cabinets.push(cabinet);
                    offset += advance;
                    continue;
                }
                offset += SIGNATURE.len();
            } else {
                offset += 1;
            }
        }
        cabinets
    }
}
