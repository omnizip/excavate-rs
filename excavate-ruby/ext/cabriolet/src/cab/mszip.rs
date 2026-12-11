//! MSZIP decoder, ported from the Ruby cabriolet `Decompressors::MSZIP`
//! and `Huffman::Decoder` (`READ_HUFFSYM`).
//!
//! Each CFDATA payload carries the `CK` signature followed by one raw
//! deflate stream whose LZ77 matches reference the shared 32 KiB ring
//! window across blocks. The port is a faithful translation of the Ruby
//! hand-written inflate (the block loop stops at the last-block flag and
//! decodes symbols until END-OF-BLOCK, code 256).

use crate::cab::structures::FRAME_SIZE;
use crate::error::{Error, Result};
use crate::huffman;

const LITERAL_MAXSYMBOLS: usize = 288;
const DISTANCE_MAXSYMBOLS: usize = 32;

const SIGNATURE_C: u8 = 0x43; // 'C'
const SIGNATURE_K: u8 = 0x4B; // 'K'

const LIT_LENGTHS: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LIT_EXTRABITS: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_OFFSETS: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRABITS: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const BITLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// LSB-first bit reader over one CFDATA payload (after the `CK` bytes).
struct BitReader<'a> {
    data: &'a [u8],
    cursor: usize,
    bit_buffer: u32,
    bits_left: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            cursor: 0,
            bit_buffer: 0,
            bits_left: 0,
        }
    }

    fn refill(&mut self, need: usize) -> Result<()> {
        while self.bits_left < need {
            if self.cursor >= self.data.len() {
                return Err(Error::UnexpectedEof {
                    what: "MSZIP bitstream",
                });
            }
            self.bit_buffer |= u32::from(self.data[self.cursor]) << self.bits_left;
            self.bits_left += 8;
            self.cursor += 1;
        }
        Ok(())
    }

    fn read_bits(&mut self, count: usize) -> Result<u32> {
        self.refill(count)?;
        let value = self.bit_buffer & ((1u32 << count).wrapping_sub(1).max(1));
        if count == 32 {
            self.bit_buffer = 0;
            self.bits_left = 0;
        } else {
            self.bit_buffer >>= count;
            self.bits_left -= count;
        }
        Ok(value)
    }

    fn next_bit(&mut self) -> Result<bool> {
        self.refill(1)?;
        let bit = self.bit_buffer & 1;
        self.bit_buffer >>= 1;
        self.bits_left -= 1;
        Ok(bit != 0)
    }

    fn byte_align(&mut self) {
        self.bit_buffer = 0;
        self.bits_left = 0;
    }
}

/// Decodes a whole MSZIP folder from its per-block payloads and returns
/// the folder stream (the concatenated frame outputs).
pub fn decode_folder(blocks: &[&[u8]]) -> Result<Vec<u8>> {
    let mut window = vec![0u8; FRAME_SIZE];
    let mut window_posn: usize = 0;
    let mut stream = Vec::new();

    for payload in blocks {
        if payload.len() < 2 || payload[0] != SIGNATURE_C || payload[1] != SIGNATURE_K {
            return Err(Error::InvalidSignature {
                expected: "CK".to_string(),
                got: payload
                    .get(..2)
                    .map(|b| format!("{b:02X?}"))
                    .unwrap_or_default(),
            });
        }
        let mut br = BitReader::new(&payload[2..]);
        decode_frame(&mut br, &mut window, &mut window_posn, &mut stream)?;
    }
    Ok(stream)
}

fn decode_frame(
    br: &mut BitReader,
    window: &mut [u8],
    window_posn: &mut usize,
    stream: &mut Vec<u8>,
) -> Result<()> {
    let mut literal_lengths = vec![0usize; LITERAL_MAXSYMBOLS];
    let mut distance_lengths = vec![0usize; DISTANCE_MAXSYMBOLS];

    let mut last_block = br.read_bits(1)? as usize;
    loop {
        let block_type = br.read_bits(2)?;
        match block_type {
            0 => inflate_stored_block(br, window, window_posn, stream)?,
            1 => {
                // Fixed trees (RFC 1951).
                for (i, len) in literal_lengths.iter_mut().enumerate() {
                    *len = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                distance_lengths.iter_mut().for_each(|l| *l = 5);
                inflate_huffman_block(
                    br,
                    window,
                    window_posn,
                    stream,
                    &literal_lengths,
                    &distance_lengths,
                )?;
            }
            2 => {
                build_dynamic_trees(br, &mut literal_lengths, &mut distance_lengths)?;
                inflate_huffman_block(
                    br,
                    window,
                    window_posn,
                    stream,
                    &literal_lengths,
                    &distance_lengths,
                )?;
            }
            _ => {
                return Err(Error::InvalidField {
                    field: "deflate block type",
                    value: block_type,
                })
            }
        }
        if last_block == 1 {
            break;
        }
        last_block = br.read_bits(1)? as usize;
    }

    // Flush the frame: everything decoded so far is the frame's output.
    stream.extend_from_slice(&window[..*window_posn]);
    *window_posn = 0;
    Ok(())
}

fn inflate_stored_block(
    br: &mut BitReader,
    window: &mut [u8],
    window_posn: &mut usize,
    stream: &mut Vec<u8>,
) -> Result<()> {
    br.byte_align();
    let length = br.read_bits(16)? as usize;
    let complement = br.read_bits(16)? as usize;
    if length != (!complement & 0xFFFF) {
        return Err(Error::InvalidField {
            field: "stored block length complement",
            value: complement as u32,
        });
    }
    for _ in 0..length {
        let byte = br.read_bits(8)? as u8;
        window[*window_posn] = byte;
        *window_posn += 1;
        if *window_posn == FRAME_SIZE {
            stream.extend_from_slice(window);
            *window_posn = 0;
        }
    }
    Ok(())
}

fn build_dynamic_trees(
    br: &mut BitReader,
    literal_lengths: &mut Vec<usize>,
    distance_lengths: &mut Vec<usize>,
) -> Result<()> {
    let lit_codes = br.read_bits(5)? as usize + 257;
    let dist_codes = br.read_bits(5)? as usize + 1;
    let bitlen_codes = br.read_bits(4)? as usize + 4;
    if lit_codes > LITERAL_MAXSYMBOLS || dist_codes > DISTANCE_MAXSYMBOLS {
        return Err(Error::InvalidField {
            field: "dynamic tree code counts",
            value: (lit_codes << 16) as u32 | dist_codes as u32,
        });
    }

    let mut bl_lengths = vec![0usize; 19];
    for i in 0..bitlen_codes {
        bl_lengths[BITLEN_ORDER[i]] = br.read_bits(3)? as usize;
    }
    let bl_table = huffman::DecodeTable::build(&bl_lengths);

    let mut code_lengths: Vec<usize> = Vec::with_capacity(lit_codes + dist_codes);
    while code_lengths.len() < lit_codes + dist_codes {
        let code = bl_table.decode(&mut || br.next_bit())?;
        match code {
            0..=15 => code_lengths.push(code as usize),
            16 => {
                let run = br.read_bits(2)? as usize + 3;
                let last = *code_lengths.last().unwrap_or(&0);
                for _ in 0..run {
                    code_lengths.push(last);
                }
            }
            17 => {
                let run = br.read_bits(3)? as usize + 3;
                code_lengths.resize(code_lengths.len() + run, 0);
            }
            18 => {
                let run = br.read_bits(7)? as usize + 11;
                code_lengths.resize(code_lengths.len() + run, 0);
            }
            _ => {
                return Err(Error::InvalidField {
                    field: "bit length code",
                    value: u32::from(code),
                })
            }
        }
    }

    literal_lengths.clear();
    literal_lengths.extend_from_slice(&code_lengths[..lit_codes]);
    literal_lengths.resize(LITERAL_MAXSYMBOLS, 0);
    distance_lengths.clear();
    distance_lengths.extend_from_slice(&code_lengths[lit_codes..lit_codes + dist_codes]);
    distance_lengths.resize(DISTANCE_MAXSYMBOLS, 0);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn inflate_huffman_block(
    br: &mut BitReader,
    window: &mut [u8],
    window_posn: &mut usize,
    stream: &mut Vec<u8>,
    literal_lengths: &[usize],
    distance_lengths: &[usize],
) -> Result<()> {
    let literal_table = huffman::DecodeTable::build(literal_lengths);
    let distance_table = huffman::DecodeTable::build(distance_lengths);

    loop {
        let code = literal_table.decode(&mut || br.next_bit())?;
        match code {
            0..=255 => {
                window[*window_posn] = code as u8;
                *window_posn += 1;
                if *window_posn == FRAME_SIZE {
                    stream.extend_from_slice(window);
                    *window_posn = 0;
                }
            }
            256 => return Ok(()),
            _ => {
                let code = code as usize;
                let length_code = code - 257;
                if length_code >= 29 {
                    return Err(Error::InvalidField {
                        field: "length code",
                        value: code as u32,
                    });
                }
                let mut length = LIT_LENGTHS[length_code];
                if LIT_EXTRABITS[length_code] > 0 {
                    length += br.read_bits(LIT_EXTRABITS[length_code] as usize)? as u16;
                }

                let dist_code = distance_table.decode(&mut || br.next_bit())? as usize;
                if dist_code >= 30 {
                    return Err(Error::InvalidField {
                        field: "distance code",
                        value: dist_code as u32,
                    });
                }
                let mut distance = DIST_OFFSETS[dist_code];
                if DIST_EXTRABITS[dist_code] > 0 {
                    distance += br.read_bits(DIST_EXTRABITS[dist_code] as usize)? as u16;
                }
                let distance = distance as usize;

                let match_posn = if distance > *window_posn {
                    FRAME_SIZE + *window_posn - distance
                } else {
                    *window_posn - distance
                };
                let mut mp = match_posn;
                for _ in 0..length {
                    window[*window_posn] = window[mp];
                    *window_posn += 1;
                    mp = (mp + 1) & (FRAME_SIZE - 1);
                    if *window_posn == FRAME_SIZE {
                        stream.extend_from_slice(window);
                        *window_posn = 0;
                    }
                }
            }
        }
    }
}
