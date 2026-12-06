// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Ported from eotrs 0.1.0 (https://github.com/reductoai/eotrs), itself a port of
// libeot (https://github.com/umanwizard/libeot), with checked arithmetic and
// output limits added for untrusted input.

//! MicroType Express (MTX), the compression PowerPoint applies to fonts it
//! embeds as Embedded OpenType (<https://www.w3.org/submissions/MTX/>): three
//! LZCOMP blocks holding the font's tables in Compact TrueType (CTF) form,
//! with `glyf` outlines, their push data, and their instructions apart.

mod ctf;
mod lzcomp;

/// The most bytes one decompressed block, or the rebuilt font, may hold: a
/// few times the largest real fonts, and small enough that a crafted file
/// cannot exhaust a wasm module's memory.
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// A forward-only reader over big-endian bytes.
pub(crate) struct Rd<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Rd<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// A reader over `data` starting at `pos`.
    pub(crate) fn at(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.data.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }

    pub(crate) fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    pub(crate) fn i16(&mut self) -> Option<i16> {
        Some(i16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u24(&mut self) -> Option<usize> {
        let b = self.take(3)?;
        Some(usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2]))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
}

/// The TrueType font an MTX container holds, or `None` when the data is
/// damaged or would decompress past [`MAX_BYTES`].
pub fn decompress(data: &[u8]) -> Option<Vec<u8>> {
    let mut r = Rd::new(data);
    let version = r.u8()?;
    let _copy_limit = r.u24()?;
    let (second, third) = (r.u24()?, r.u24()?);
    let block = |from: usize, to: usize| lzcomp::unpack(data.get(from..to)?, version);
    let main = block(r.pos, second)?;
    let push = block(second, third)?;
    let code = block(third, data.len())?;
    sfnt(&main, &push, &code)
}

/// A table directory entry of the CTF font: tag, offset, length.
type Entry = ([u8; 4], usize, usize);

fn sfnt(main: &[u8], push: &[u8], code: &[u8]) -> Option<Vec<u8>> {
    let mut r = Rd::new(main);
    r.u32()?;
    let n = r.u16()?;
    r.take(6)?;
    let mut dir: Vec<Entry> = Vec::new();
    for _ in 0..n {
        let tag: [u8; 4] = r.take(4)?.try_into().ok()?;
        r.u32()?;
        let offset = usize::try_from(r.u32()?).ok()?;
        let len = usize::try_from(r.u32()?).ok()?;
        // Device metrics MTX drops (and rebuilds only for hinting tools).
        if &tag != b"hdmx" && &tag != b"VDMX" {
            dir.push((tag, offset, len));
        }
    }
    let table = |tag: &[u8; 4]| -> Option<&[u8]> {
        let &(_, offset, len) = dir.iter().find(|t| &t.0 == tag)?;
        main.get(offset..offset.checked_add(len)?)
    };
    let head = table(b"head")?;
    let maxp = table(b"maxp")?;
    table(b"hmtx")?;
    let long_loca = Rd::at(head, 50).i16()? != 0;
    let glyph_count = Rd::at(maxp, 4).u16()?;
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    if let Some(&(_, offset, _)) = dir.iter().find(|t| &t.0 == b"glyf") {
        let mut streams = ctf::Streams {
            glyphs: Rd::at(main, offset),
            push: Rd::new(push),
            code: Rd::new(code),
        };
        let (glyf, loca) = ctf::glyf_loca(&mut streams, glyph_count, long_loca)?;
        tables.push((*b"glyf", glyf));
        tables.push((*b"loca", loca));
    }
    for &(tag, offset, len) in &dir {
        let body = match &tag {
            b"glyf" | b"loca" => continue,
            b"cvt " => ctf::cvt(&mut Rd::at(main, offset))?,
            _ => main.get(offset..offset.checked_add(len)?)?.to_vec(),
        };
        tables.push((tag, body));
    }
    assemble(tables)
}

fn checksum(b: &[u8]) -> u32 {
    b.chunks(4).fold(0u32, |s, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(w))
    })
}

/// An `sfnt` file of `tables`, sorted by tag, with `head`'s checksum
/// adjustment set.
fn assemble(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Option<Vec<u8>> {
    tables.sort_by_key(|t| t.0);
    if let Some((_, head)) = tables.iter_mut().find(|t| &t.0 == b"head")
        && let Some(adjust) = head.get_mut(8..12)
    {
        adjust.fill(0);
    }
    let n = u16::try_from(tables.len()).ok()?;
    let size = tables
        .iter()
        .try_fold(12 + 16 * usize::from(n), |s, (_, b)| {
            s.checked_add(b.len().next_multiple_of(4))
        })?;
    if size > MAX_BYTES {
        return None;
    }
    // The largest power of two not above the table count (1 for none).
    let pow = if n == 0 { 1 } else { 1u32 << n.ilog2() };
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    // Search hints, which wrap (as the format's u16 fields do) past 4096 tables.
    let count = u32::from(n);
    for v in [count, pow * 16, pow.trailing_zeros(), (count - pow) * 16] {
        out.extend_from_slice(&(v as u16).to_be_bytes());
    }
    let mut offset = 12 + 16 * usize::from(n);
    let mut head_at = None;
    for (tag, body) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(body).to_be_bytes());
        out.extend_from_slice(&u32::try_from(offset).ok()?.to_be_bytes());
        out.extend_from_slice(&u32::try_from(body.len()).ok()?.to_be_bytes());
        if tag == b"head" {
            head_at = Some(offset);
        }
        offset += body.len().next_multiple_of(4);
    }
    for (_, body) in &tables {
        out.extend_from_slice(body);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(at) = head_at {
        let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out.get_mut(at + 8..at + 12)?
            .copy_from_slice(&adjust.to_be_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod test;
