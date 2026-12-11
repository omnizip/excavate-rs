//! Quantum decoder, ported from the Ruby cabriolet
//! `Decompressors::Quantum` + `QuantumShared` (libmspack `qtmd.c`
//! lineage): adaptive arithmetic coding with 9 models over a 16-bit
//! h/l/c register range.
//!
//! Wire format: 16-bit little-endian words, bits consumed MSB-first
//! within each word; frames are 32 KiB, byte-aligned at frame end with
//! a 0xFF trailer marker.

use crate::error::{Error, Result};

const FRAME_SIZE: usize = 32_768;

/// Position slot base offsets (libmspack qtmd.c).
const POSITION_BASE: [usize; 42] = [
    0, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384, 512, 768, 1024, 1536,
    2048, 3072, 4096, 6144, 8192, 12288, 16384, 24576, 32768, 49152, 65536, 98304, 131072, 196608,
    262144, 393216, 524288, 786432, 1048576, 1572864,
];

const EXTRA_BITS: [usize; 42] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18, 19, 19,
];

const LENGTH_BASE: [usize; 27] = [
    0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 14, 18, 22, 26, 30, 38, 46, 54, 62, 78, 94, 110, 126, 158, 190,
    222, 254,
];

const LENGTH_EXTRA: [usize; 27] = [
    0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// Model vector indices.
const MODEL_LIT0: usize = 0;
const MODEL_LIT1: usize = 1;
const MODEL_LIT2: usize = 2;
const MODEL_LIT3: usize = 3;
const MODEL_MATCH24: usize = 4;
const MODEL_MATCH36: usize = 5;
const MODEL_MATCHVAR: usize = 6;
const MODEL_MATCHVARLEN: usize = 7;
const MODEL_SELECTOR: usize = 8;

/// One symbol in an adaptive arithmetic model.
#[derive(Debug, Clone, Copy)]
struct ModelSymbol {
    sym: u32,
    cumfreq: u32,
}

/// An adaptive arithmetic model: `entries` symbols plus one sentinel
/// (`syms[entries]`, cumfreq 0); `shiftsleft` frames until full rebuild.
struct Model {
    syms: Vec<ModelSymbol>,
    entries: usize,
    shiftsleft: i32,
}

impl Model {
    fn new(start: usize, len: usize) -> Self {
        let syms = (0..=len)
            .map(|i| ModelSymbol {
                sym: (start + i) as u32,
                cumfreq: (len - i) as u32,
            })
            .collect();
        Self {
            syms,
            entries: len,
            shiftsleft: 4,
        }
    }
}

/// Linear MSB-first bit cursor over 16-bit LE words; pads zeros past the
/// end (the Ruby Quantum `MSBBitstream#read_byte` returns 0 at buffer
/// end, so reads past EOF decode as zero bits — no EOF error exists).
struct MsbBitReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> MsbBitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn next_bit(&mut self) -> u32 {
        let byte = if self.pos >> 3 < self.data.len() {
            self.data[self.pos >> 3]
        } else {
            0
        };
        let bit = u32::from((byte >> (7 - (self.pos & 7))) & 1);
        self.pos += 1;
        bit
    }

    fn read_bits(&mut self, num_bits: usize) -> u32 {
        let mut value = 0u32;
        for _ in 0..num_bits {
            value = (value << 1) | self.next_bit();
        }
        value
    }

    fn byte_align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
}

/// Quantum decoder for one folder stream.
pub struct QuantumDecoder<'a> {
    br: MsbBitReader<'a>,
    window: Vec<u8>,
    window_posn: usize,
    frame_todo: usize,
    h: u32,
    l: u32,
    c: u32,
    header_read: bool,
    #[allow(dead_code)]
    window_bits: u32,
    window_size: usize,
    models: Vec<Model>,
}

impl<'a> QuantumDecoder<'a> {
    pub fn new(input: &'a [u8], window_bits: u32) -> Result<Self> {
        if !(10..=21).contains(&window_bits) {
            return Err(Error::InvalidField {
                field: "Quantum window_bits",
                value: window_bits,
            });
        }
        let window_size = 1usize << window_bits;
        let i = (window_bits as usize) * 2;

        let models = vec![
            Model::new(0, 64),        // MODEL_LIT0
            Model::new(64, 64),       // MODEL_LIT1
            Model::new(128, 64),      // MODEL_LIT2
            Model::new(192, 64),      // MODEL_LIT3
            Model::new(0, i.min(24)), // MODEL_MATCH24
            Model::new(0, i.min(36)), // MODEL_MATCH36
            Model::new(0, i),         // MODEL_MATCHVAR
            Model::new(0, 27),        // MODEL_MATCHVARLEN
            Model::new(0, 7),         // MODEL_SELECTOR
        ];

        Ok(Self {
            br: MsbBitReader::new(input),
            window: vec![0u8; window_size],
            window_posn: 0,
            frame_todo: FRAME_SIZE,
            h: 0xFFFF,
            l: 0,
            c: 0,
            header_read: false,
            window_bits,
            window_size,
            models,
        })
    }

    /// Decode the whole folder stream (`output_length` bytes).
    pub fn decode_folder(&mut self, output_length: usize) -> Result<Vec<u8>> {
        let mut output = Vec::with_capacity(output_length.min(1 << 30));
        let mut bytes_todo = output_length;

        while bytes_todo > 0 {
            if !self.header_read {
                // Ruby `read_frame_header`: initialize the C register.
                self.h = 0xFFFF;
                self.l = 0;
                self.c = self.br.read_bits(16);
                self.header_read = true;
            }

            let frame_end = self.window_posn
                + bytes_todo
                    .min(self.frame_todo)
                    .min(self.window_size - self.window_posn);

            while self.window_posn < frame_end {
                let selector = self.decode_model_symbol(MODEL_SELECTOR)? as usize;

                if selector < 4 {
                    let lit_model = match selector {
                        0 => MODEL_LIT0,
                        1 => MODEL_LIT1,
                        2 => MODEL_LIT2,
                        _ => MODEL_LIT3,
                    };
                    let sym = self.decode_model_symbol(lit_model)? as u8;
                    self.window[self.window_posn] = sym;
                    self.window_posn += 1;
                    self.frame_todo -= 1;
                } else {
                    let (match_offset, match_length) = self.decode_match(selector)?;
                    if self.window_posn + match_length > self.window_size {
                        return Err(Error::InvalidField {
                            field: "Quantum match exceeds window boundary",
                            value: (self.window_posn + match_length) as u32,
                        });
                    }
                    self.frame_todo -= match_length;
                    self.copy_match(match_offset, match_length);
                }
            }

            // Emit the decoded window prefix (wrap flushes at the end).
            let output_amount = self.window_posn.min(bytes_todo);
            output.extend_from_slice(&self.window[..output_amount]);
            bytes_todo -= output_amount;

            if self.frame_todo == 0 {
                // Frame complete: byte-align, skip trailer until 0xFF,
                // re-read the frame header next iteration.
                self.br.byte_align();
                while self.br.read_bits(8) != 0xFF {}
                self.header_read = false;
                self.frame_todo = FRAME_SIZE;
            }

            if self.window_posn == self.window_size {
                self.window_posn = 0;
            }
        }

        Ok(output)
    }

    fn decode_model_symbol(&mut self, model_index: usize) -> Result<u32> {
        let range = ((self.h - self.l) & 0xFFFF) + 1;
        let symf = ((self
            .c
            .wrapping_sub(self.l)
            .wrapping_add(1)
            .wrapping_mul(self.models[model_index].syms[0].cumfreq)
            .wrapping_sub(1))
            / range)
            & 0xFFFF;

        let mut i = 1usize;
        while i < self.models[model_index].entries {
            if u64::from(self.models[model_index].syms[i].cumfreq) <= u64::from(symf) {
                break;
            }
            i += 1;
        }

        let sym = self.models[model_index].syms[i - 1].sym;

        let range2 = (self.h - self.l) + 1;
        let symf0 = self.models[model_index].syms[0].cumfreq;
        self.h = self.l + (self.models[model_index].syms[i - 1].cumfreq * range2) / symf0 - 1;
        self.l += (self.models[model_index].syms[i].cumfreq * range2) / symf0;

        let mut j = i.saturating_sub(1);
        loop {
            self.models[model_index].syms[j].cumfreq += 8;
            if j == 0 {
                break;
            }
            j -= 1;
        }

        if self.models[model_index].syms[0].cumfreq > 3800 {
            self.update_model(model_index);
        }

        self.normalize_range();
        Ok(sym)
    }

    fn normalize_range(&mut self) {
        loop {
            if (self.l & 0x8000) != (self.h & 0x8000) {
                // Underflow: bit 14 of l set while bit 14 of h clear.
                if self.l & 0x4000 == 0 || self.h & 0x4000 != 0 {
                    break;
                }
                self.c ^= 0x4000;
                self.l &= 0x3FFF;
                self.h |= 0x4000;
            }
            self.l = (self.l << 1) & 0xFFFF;
            self.h = ((self.h << 1) | 1) & 0xFFFF;
            let bit = self.br.next_bit();
            self.c = ((self.c << 1) | bit) & 0xFFFF;
        }
    }

    fn update_model(&mut self, model_index: usize) {
        let model = &mut self.models[model_index];
        model.shiftsleft -= 1;

        if model.shiftsleft > 0 {
            for i in (0..model.entries).rev() {
                model.syms[i].cumfreq >>= 1;
                if model.syms[i].cumfreq <= model.syms[i + 1].cumfreq {
                    model.syms[i].cumfreq = model.syms[i + 1].cumfreq + 1;
                }
            }
        } else {
            model.shiftsleft = 50;
            for i in 0..model.entries {
                model.syms[i].cumfreq -= model.syms[i + 1].cumfreq;
                model.syms[i].cumfreq += 1;
                model.syms[i].cumfreq >>= 1;
            }
            for i in 0..model.entries.saturating_sub(1) {
                for j in (i + 1)..model.entries {
                    if model.syms[i].cumfreq < model.syms[j].cumfreq {
                        model.syms.swap(i, j);
                    }
                }
            }
            for i in (0..model.entries).rev() {
                model.syms[i].cumfreq += model.syms[i + 1].cumfreq;
            }
        }
    }

    /// Ruby `decode_match`: selectors 4/5 (fixed length), 6 (variable).
    fn decode_match(&mut self, selector: usize) -> Result<(usize, usize)> {
        match selector {
            MODEL_MATCH24 => {
                let sym = self.decode_model_symbol(MODEL_MATCH24).unwrap_or(0) as usize;
                let extra = if EXTRA_BITS.len() > sym {
                    EXTRA_BITS[sym]
                } else {
                    0
                };
                let extra = if extra > 0 {
                    self.br.read_bits(extra) as usize
                } else {
                    0
                };
                Ok((POSITION_BASE[sym] + extra + 1, 3))
            }
            MODEL_MATCH36 => {
                let sym = self.decode_model_symbol(MODEL_MATCH36).unwrap_or(0) as usize;
                let extra = if EXTRA_BITS.len() > sym {
                    EXTRA_BITS[sym]
                } else {
                    0
                };
                let extra = if extra > 0 {
                    self.br.read_bits(extra) as usize
                } else {
                    0
                };
                Ok((POSITION_BASE[sym] + extra + 1, 4))
            }
            MODEL_MATCHVAR => {
                let len_sym = self.decode_model_symbol(MODEL_MATCHVARLEN).unwrap_or(0) as usize;
                let length_extra = if LENGTH_EXTRA.len() > len_sym {
                    LENGTH_EXTRA[len_sym]
                } else {
                    0
                };
                let length = LENGTH_BASE[len_sym] + length_extra + 5;
                let off_sym = self.decode_model_symbol(MODEL_MATCHVAR).unwrap_or(0) as usize;
                let offset_extra = if EXTRA_BITS.len() > off_sym {
                    EXTRA_BITS[off_sym]
                } else {
                    0
                };
                let offset = POSITION_BASE[off_sym] + offset_extra + 1;
                Ok((offset, length))
            }
            _ => Ok((0, 0)),
        }
    }

    fn copy_match(&mut self, offset: usize, length: usize) {
        for _ in 0..length {
            let src = if offset > self.window_posn {
                self.window_size - (offset - self.window_posn)
            } else {
                self.window_posn - offset
            };
            self.window[self.window_posn] = self.window[src];
            self.window_posn += 1;
        }
    }
}
