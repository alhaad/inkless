//! Pure-Rust PNG encoder with adaptive scanline filtering (None/Sub/Up/Average/Paeth),
//! RFC 1950 zlib framing, fast LZ77 + RFC 1951 Fixed-Huffman DEFLATE compression,
//! IEEE 802.3 CRC-32, and Adler-32 checksums.

use inkless_svg::Document;

use crate::canvas::Pixmap;
use crate::raster::{render_document, RenderOptions};

/// Standard 8-byte PNG file signature.
const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Renders `doc` with `opts` and encodes the resulting RGBA8 [`Pixmap`] as a PNG byte vector.
pub fn render_png(doc: &Document, opts: &RenderOptions) -> Result<Vec<u8>, String> {
    let pixmap = render_document(doc, opts)?;
    Ok(encode_png(&pixmap))
}

/// Encodes an RGBA8 [`Pixmap`] into a compact, spec-compliant 8-bit RGBA PNG byte buffer.
pub fn encode_png(pixmap: &Pixmap) -> Vec<u8> {
    let width = pixmap.width;
    let height = pixmap.height;

    // 1. Build adaptively filtered scanlines (1 filter byte + width * 4 RGBA bytes per row).
    let filtered = filter_scanlines(pixmap);

    // 2. Compress filtered scanlines into an RFC 1950 zlib stream (Fixed-Huffman + LZ77).
    let zlib_data = zlib_compress(&filtered, (width as usize) * 4 + 1);

    // 3. Assemble PNG chunks: signature + IHDR + IDAT + IEND.
    let mut out = Vec::with_capacity(64 + zlib_data.len());
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth: 8
    ihdr[9] = 6; // color type: 6 (RGBA)
    ihdr[10] = 0; // compression method: deflate
    ihdr[11] = 0; // filter method: adaptive
    ihdr[12] = 0; // interlace: none
    write_chunk(&mut out, *b"IHDR", &ihdr);

    write_chunk(&mut out, *b"IDAT", &zlib_data);
    write_chunk(&mut out, *b"IEND", &[]);
    out
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: [u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&chunk_type);
    out.extend_from_slice(data);
    let crc = crc32_chunk(chunk_type, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Computes the IEEE 802.3 CRC-32 checksum over `chunk_type ++ data`.
pub(crate) fn crc32_chunk(chunk_type: [u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Computes the RFC 1950 Adler-32 checksum over `data`.
pub(crate) fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= MOD_ADLER;
        s2 %= MOD_ADLER;
    }
    (s2 << 16) | s1
}

#[inline]
fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let a = a as i32;
    let b = b as i32;
    let c = c as i32;
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

/// Applies adaptive per-row PNG scanline filtering (selecting the minimum-SAD filter among
/// None, Sub, Up, Average, and Paeth for each row).
fn filter_scanlines(pixmap: &Pixmap) -> Vec<u8> {
    let w = pixmap.width as usize;
    let h = pixmap.height as usize;
    let row_bytes = w * 4;
    let bpp = 4usize;

    let mut out = Vec::with_capacity(h * (row_bytes + 1));
    if h == 0 || row_bytes == 0 {
        return out;
    }

    let zero_row = vec![0u8; row_bytes];
    let mut cand_sub = vec![0u8; row_bytes];
    let mut cand_up = vec![0u8; row_bytes];
    let mut cand_avg = vec![0u8; row_bytes];
    let mut cand_paeth = vec![0u8; row_bytes];

    for y in 0..h {
        let cur = &pixmap.data[y * row_bytes..(y + 1) * row_bytes];
        let prev = if y == 0 {
            &zero_row[..]
        } else {
            &pixmap.data[(y - 1) * row_bytes..y * row_bytes]
        };

        let mut sad_none: u64 = 0;
        let mut sad_sub: u64 = 0;
        let mut sad_up: u64 = 0;
        let mut sad_avg: u64 = 0;
        let mut sad_paeth: u64 = 0;

        for i in 0..row_bytes {
            let x = cur[i];
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };

            let f_sub = x.wrapping_sub(a);
            let f_up = x.wrapping_sub(b);
            let f_avg = x.wrapping_sub((((a as u16) + (b as u16)) >> 1) as u8);
            let f_paeth = x.wrapping_sub(paeth_predictor(a, b, c));

            cand_sub[i] = f_sub;
            cand_up[i] = f_up;
            cand_avg[i] = f_avg;
            cand_paeth[i] = f_paeth;

            sad_none += (x as i8).unsigned_abs() as u64;
            sad_sub += (f_sub as i8).unsigned_abs() as u64;
            sad_up += (f_up as i8).unsigned_abs() as u64;
            sad_avg += (f_avg as i8).unsigned_abs() as u64;
            sad_paeth += (f_paeth as i8).unsigned_abs() as u64;
        }

        let mut best_type = 0u8;
        let mut best_sad = sad_none;
        if sad_sub < best_sad {
            best_sad = sad_sub;
            best_type = 1;
        }
        if sad_up < best_sad {
            best_sad = sad_up;
            best_type = 2;
        }
        if sad_avg < best_sad {
            best_sad = sad_avg;
            best_type = 3;
        }
        if sad_paeth < best_sad {
            best_type = 4;
        }

        out.push(best_type);
        match best_type {
            0 => out.extend_from_slice(cur),
            1 => out.extend_from_slice(&cand_sub),
            2 => out.extend_from_slice(&cand_up),
            3 => out.extend_from_slice(&cand_avg),
            _ => out.extend_from_slice(&cand_paeth),
        }
    }

    out
}

// ---------------------------------------------------------------------------
// RFC 1950 Zlib + RFC 1951 LZ77 / Fixed-Huffman DEFLATE Compressor
// ---------------------------------------------------------------------------

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u64,
    bit_count: u32,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn write_bits_lsb(&mut self, value: u32, count: u32) {
        self.bit_buf |= (value as u64) << self.bit_count;
        self.bit_count += count;
        while self.bit_count >= 8 {
            self.out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
        }
    }

    #[inline]
    fn write_bits_msb(&mut self, code: u32, count: u32) {
        // RFC 1951 Huffman codes are packed MSB-first into the LSB-first bitstream.
        let mut rev = 0u32;
        let mut c = code;
        for _ in 0..count {
            rev = (rev << 1) | (c & 1);
            c >>= 1;
        }
        self.write_bits_lsb(rev, count);
    }

    fn flush_to_byte(&mut self) {
        if self.bit_count > 0 {
            self.out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf = 0;
            self.bit_count = 0;
        }
    }

    fn write_fixed_litlen(&mut self, sym: u16) {
        if sym <= 143 {
            self.write_bits_msb(0x30 + (sym as u32), 8);
        } else if sym <= 255 {
            self.write_bits_msb(0x190 + ((sym - 144) as u32), 9);
        } else if sym <= 279 {
            self.write_bits_msb((sym - 256) as u32, 7);
        } else {
            self.write_bits_msb(0xC0 + ((sym - 280) as u32), 8);
        }
    }

    fn write_length_distance(&mut self, length: usize, distance: usize) {
        let (len_sym, len_extra_bits, len_extra_val) = encode_length(length);
        self.write_fixed_litlen(len_sym);
        if len_extra_bits > 0 {
            self.write_bits_lsb(len_extra_val, len_extra_bits);
        }

        let (dist_sym, dist_extra_bits, dist_extra_val) = encode_distance(distance);
        self.write_bits_msb(dist_sym as u32, 5);
        if dist_extra_bits > 0 {
            self.write_bits_lsb(dist_extra_val, dist_extra_bits);
        }
    }
}

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

#[inline]
fn encode_length(length: usize) -> (u16, u32, u32) {
    debug_assert!((3..=258).contains(&length));
    if length == 258 {
        return (285, 0, 0);
    }
    let l = length as u16;
    for i in (0..28).rev() {
        if l >= LEN_BASE[i] {
            return (257 + i as u16, LEN_EXTRA[i], (l - LEN_BASE[i]) as u32);
        }
    }
    (257, 0, 0)
}

#[inline]
fn encode_distance(dist: usize) -> (u16, u32, u32) {
    debug_assert!((1..=32768).contains(&dist));
    let d = dist as u16;
    for i in (0..30).rev() {
        if d >= DIST_BASE[i] {
            return (i as u16, DIST_EXTRA[i], (d - DIST_BASE[i]) as u32);
        }
    }
    (0, 0, 0)
}

#[inline]
fn hash3(data: &[u8], pos: usize) -> usize {
    let v =
        ((data[pos] as usize) << 16) ^ ((data[pos + 1] as usize) << 8) ^ (data[pos + 2] as usize);
    ((v.wrapping_mul(0x1E35_A7BD)) >> 17) & 0x7FFF
}

#[inline]
fn match_len(data: &[u8], a: usize, b: usize, max_len: usize) -> usize {
    let mut len = 0usize;
    while len < max_len && data[a + len] == data[b + len] {
        len += 1;
    }
    len
}

fn zlib_compress(input: &[u8], row_stride: usize) -> Vec<u8> {
    const WINDOW_SIZE: usize = 32768;
    const WINDOW_MASK: usize = WINDOW_SIZE - 1;
    const MAX_MATCH: usize = 258;
    const MIN_MATCH: usize = 3;
    const MAX_CHAIN: usize = 16;

    let mut bw = BitWriter::with_capacity(input.len() / 2 + 16);
    // Zlib header: CMF = 0x78 (deflate, 32K window), FLG = 0x9C ((0x78*256 + 0x9C) % 31 == 0)
    bw.out.push(0x78);
    bw.out.push(0x9C);

    // Final block (BFINAL = 1), Fixed Huffman (BTYPE = 01).
    bw.write_bits_lsb(1, 1);
    bw.write_bits_lsb(0b01, 2);

    let len = input.len();
    let mut head = vec![u32::MAX; 1 << 15];
    let mut prev = vec![u32::MAX; WINDOW_SIZE];

    let mut pos = 0usize;
    while pos < len {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        let remaining = len - pos;

        if remaining >= MIN_MATCH {
            let max_l = remaining.min(MAX_MATCH);

            // Fast RLE probe (distance = 1, very common after Paeth/Sub filtering!)
            if pos >= 1 && input[pos - 1] == input[pos] {
                let l = match_len(input, pos - 1, pos, max_l);
                if l >= MIN_MATCH {
                    best_len = l;
                    best_dist = 1;
                }
            }

            // Probe previous-row stride if within sliding window
            if best_len < MAX_MATCH
                && row_stride > 1
                && row_stride <= WINDOW_SIZE
                && pos >= row_stride
            {
                let cand = pos - row_stride;
                if input[cand] == input[pos]
                    && input[cand + 1] == input[pos + 1]
                    && input[cand + 2] == input[pos + 2]
                {
                    let l = match_len(input, cand, pos, max_l);
                    if l > best_len && l >= MIN_MATCH {
                        best_len = l;
                        best_dist = row_stride;
                    }
                }
            }

            // Hash-chain lookup for general LZ77 matches
            let h = hash3(input, pos);
            let mut cand_u32 = head[h];
            prev[pos & WINDOW_MASK] = cand_u32;
            head[h] = pos as u32;

            if best_len < MAX_MATCH {
                let mut steps = 0usize;
                while cand_u32 != u32::MAX && steps < MAX_CHAIN {
                    let cand = cand_u32 as usize;
                    let dist = pos - cand;
                    if dist == 0 || dist > WINDOW_SIZE {
                        break;
                    }
                    if input[cand + best_len.min(max_l - 1)] == input[pos + best_len.min(max_l - 1)]
                        && input[cand] == input[pos]
                        && input[cand + 1] == input[pos + 1]
                        && input[cand + 2] == input[pos + 2]
                    {
                        let l = match_len(input, cand, pos, max_l);
                        if l > best_len && l >= MIN_MATCH {
                            best_len = l;
                            best_dist = dist;
                            if best_len == max_l {
                                break;
                            }
                        }
                    }
                    cand_u32 = prev[cand & WINDOW_MASK];
                    steps += 1;
                }
            }
        }

        if best_len >= MIN_MATCH {
            bw.write_length_distance(best_len, best_dist);
            // Insert intermediate positions into hash table (up to a small cap to stay fast on long runs).
            let insert_end = (pos + best_len).min(len.saturating_sub(2));
            let cap_end = (pos + 16).min(insert_end);
            for p in (pos + 1)..cap_end {
                let h = hash3(input, p);
                prev[p & WINDOW_MASK] = head[h];
                head[h] = p as u32;
            }
            pos += best_len;
        } else {
            bw.write_fixed_litlen(input[pos] as u16);
            pos += 1;
        }
    }

    // End-of-block symbol (256)
    bw.write_fixed_litlen(256);
    bw.flush_to_byte();

    // RFC 1950 trailing Adler-32 checksum (big-endian)
    let checksum = adler32(input);
    bw.out.extend_from_slice(&checksum.to_be_bytes());
    bw.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkless_svg::Color;

    /// Pure-Rust Fixed-Huffman DEFLATE + zlib + PNG decoder used exclusively in tests
    /// to verify 100% spec validity and exact pixel-for-pixel roundtrip!
    struct BitReader<'a> {
        data: &'a [u8],
        byte_pos: usize,
        bit_pos: u8,
    }

    impl<'a> BitReader<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self {
                data,
                byte_pos: 0,
                bit_pos: 0,
            }
        }

        fn read_bit(&mut self) -> u32 {
            assert!(self.byte_pos < self.data.len(), "unexpected EOF in DEFLATE");
            let b = ((self.data[self.byte_pos] >> self.bit_pos) & 1) as u32;
            self.bit_pos += 1;
            if self.bit_pos == 8 {
                self.bit_pos = 0;
                self.byte_pos += 1;
            }
            b
        }

        fn read_bits_lsb(&mut self, count: u32) -> u32 {
            let mut val = 0u32;
            for i in 0..count {
                val |= self.read_bit() << i;
            }
            val
        }

        fn read_bits_msb(&mut self, count: u32) -> u32 {
            let mut val = 0u32;
            for _ in 0..count {
                val = (val << 1) | self.read_bit();
            }
            val
        }

        fn read_fixed_litlen(&mut self) -> u16 {
            let c7 = self.read_bits_msb(7);
            if c7 <= 0b0010111 {
                return (256 + c7) as u16;
            }
            let c8 = (c7 << 1) | self.read_bit();
            if (0x30..=0xBF).contains(&c8) {
                return (c8 - 0x30) as u16;
            }
            if (0xC0..=0xC7).contains(&c8) {
                return (280 + (c8 - 0xC0)) as u16;
            }
            let c9 = (c8 << 1) | self.read_bit();
            assert!(
                (0x190..=0x1FF).contains(&c9),
                "invalid fixed huffman code {c9:#x}"
            );
            (144 + (c9 - 0x190)) as u16
        }
    }

    fn decode_and_verify_png(png: &[u8]) -> Pixmap {
        assert!(png.len() >= 8);
        assert_eq!(&png[0..8], &PNG_SIGNATURE);

        let mut pos = 8usize;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut idat = Vec::new();
        let mut saw_ihdr = false;
        let mut saw_iend = false;

        while pos < png.len() {
            let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
            let ctype: [u8; 4] = png[pos + 4..pos + 8].try_into().unwrap();
            let cdata = &png[pos + 8..pos + 8 + len];
            let stored_crc =
                u32::from_be_bytes(png[pos + 8 + len..pos + 12 + len].try_into().unwrap());
            assert_eq!(
                crc32_chunk(ctype, cdata),
                stored_crc,
                "CRC mismatch for chunk {:?}",
                std::str::from_utf8(&ctype)
            );
            pos += 12 + len;

            match &ctype {
                b"IHDR" => {
                    saw_ihdr = true;
                    assert_eq!(len, 13);
                    width = u32::from_be_bytes(cdata[0..4].try_into().unwrap());
                    height = u32::from_be_bytes(cdata[4..8].try_into().unwrap());
                    assert_eq!(cdata[8], 8);
                    assert_eq!(cdata[9], 6);
                }
                b"IDAT" => idat.extend_from_slice(cdata),
                b"IEND" => {
                    saw_iend = true;
                    assert_eq!(len, 0);
                }
                _ => {}
            }
        }
        assert!(saw_ihdr && saw_iend);

        // Verify zlib header & FCHECK
        assert!(idat.len() >= 6);
        let cmf = idat[0];
        let flg = idat[1];
        assert_eq!(cmf & 0x0F, 8);
        assert_eq!(((cmf as u16) * 256 + (flg as u16)) % 31, 0);

        // Inflate fixed-Huffman stream
        let mut br = BitReader::new(&idat[2..idat.len() - 4]);
        let bfinal = br.read_bits_lsb(1);
        let btype = br.read_bits_lsb(2);
        assert_eq!(bfinal, 1);
        assert_eq!(btype, 1);

        let mut raw = Vec::new();
        loop {
            let sym = br.read_fixed_litlen();
            if sym < 256 {
                raw.push(sym as u8);
            } else if sym == 256 {
                break;
            } else {
                let li = (sym - 257) as usize;
                let length = (LEN_BASE[li] as usize) + (br.read_bits_lsb(LEN_EXTRA[li]) as usize);
                let di = br.read_bits_msb(5) as usize;
                let dist = (DIST_BASE[di] as usize) + (br.read_bits_lsb(DIST_EXTRA[di]) as usize);
                for _ in 0..length {
                    let b = raw[raw.len() - dist];
                    raw.push(b);
                }
            }
        }

        // Verify Adler-32
        let stored_adler = u32::from_be_bytes(idat[idat.len() - 4..].try_into().unwrap());
        assert_eq!(adler32(&raw), stored_adler, "Adler-32 mismatch");

        // Unfilter PNG scanlines
        let row_bytes = (width as usize) * 4;
        assert_eq!(raw.len(), (height as usize) * (row_bytes + 1));
        let mut pm = Pixmap::new(width, height);
        for y in 0..(height as usize) {
            let ftype = raw[y * (row_bytes + 1)];
            let src_row = &raw[y * (row_bytes + 1) + 1..(y + 1) * (row_bytes + 1)];
            for i in 0..row_bytes {
                let x = src_row[i];
                let a = if i >= 4 {
                    pm.data[y * row_bytes + i - 4]
                } else {
                    0
                };
                let b = if y > 0 {
                    pm.data[(y - 1) * row_bytes + i]
                } else {
                    0
                };
                let c = if y > 0 && i >= 4 {
                    pm.data[(y - 1) * row_bytes + i - 4]
                } else {
                    0
                };
                let recon = match ftype {
                    0 => x,
                    1 => x.wrapping_add(a),
                    2 => x.wrapping_add(b),
                    3 => x.wrapping_add((((a as u16) + (b as u16)) >> 1) as u8),
                    4 => x.wrapping_add(paeth_predictor(a, b, c)),
                    _ => panic!("invalid filter type {ftype}"),
                };
                pm.data[y * row_bytes + i] = recon;
            }
        }
        pm
    }

    #[test]
    fn png_roundtrip_and_compression_ratio() {
        let mut pm = Pixmap::new(128, 96);
        pm.fill(Color::rgb(240, 245, 250));
        // Gradient + geometric block + semi-transparent band
        for y in 10..86 {
            for x in 10..118 {
                let r = ((x * 2) & 0xFF) as u8;
                let g = ((y * 3) & 0xFF) as u8;
                let b = 180u8;
                let a = if y > 50 { 160 } else { 255 };
                pm.set_pixel(x, y, Color::rgba(r, g, b, a));
            }
        }

        let png = encode_png(&pm);
        // Raw RGBA is 128*96*4 = 49,152 bytes; compressed PNG should be dramatically smaller!
        assert!(
            png.len() < pm.data.len() / 5,
            "expected compact PNG (< {} bytes), got {} bytes",
            pm.data.len() / 5,
            png.len()
        );

        let decoded = decode_and_verify_png(&png);
        assert_eq!(decoded, pm);
    }
}
