//! LZCOMP blocks written here with literals only (each symbol coded with
//! the same adaptive tree the decoder keeps), to check the run-length stage
//! and its output limit.

use super::*;

/// MSB-first bit writer.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    used: u32,
}

impl Writer {
    fn bit(&mut self, b: bool) {
        if self.used.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if b {
            *self.bytes.last_mut().unwrap() |= 0x80 >> (self.used % 8);
        }
        self.used += 1;
    }

    fn value(&mut self, v: u32, n: u32) {
        for i in (0..n).rev() {
            self.bit(v >> i & 1 == 1);
        }
    }
}

/// A run-length coded block of literal `bytes`.
fn block(bytes: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.bit(true);
    w.value(bytes.len() as u32, 24);
    let mut ranges = 1;
    while (1usize << (3 * ranges)) < bytes.len() {
        ranges += 1;
    }
    let mut sym = Ahuff::new(256 + 8 * ranges + 3);
    for &b in bytes {
        let leaf = sym.index[usize::from(b)];
        let mut path = Vec::new();
        let mut node = leaf;
        while node != ROOT {
            let up = sym.tree[node].up;
            path.push(sym.tree[up].right == node);
            node = up;
        }
        for &bit in path.iter().rev() {
            w.bit(bit);
        }
        sym.update(leaf);
    }
    w.bytes
}

#[test]
fn expands_runs() {
    // Escape 0xEE; 0xEE 0x05 'a' is five a's; 0xEE 0x00 is the escape itself.
    let data = block(&[0xEE, b'x', 0xEE, 5, b'a', 0xEE, 0, b'y']);
    assert_eq!(unpack(&data, 2).unwrap(), b"xaaaaa\xEEy");
}

#[test]
fn stops_a_run_length_bomb_at_the_limit() {
    // Each escape, 255, 'z' adds 255 bytes: past MAX_BYTES within a block
    // whose LZ output is well under 2^24.
    let triples = MAX_BYTES / 255 + 1;
    let mut bytes = vec![0xEE];
    for _ in 0..triples {
        bytes.extend([0xEE, 255, b'z']);
    }
    assert!(bytes.len() < 1 << 24);
    assert_eq!(unpack(&block(&bytes), 2), None);
    // The same runs, fewer of them, expand in full.
    let few = &bytes[..1 + 3 * 1000];
    assert_eq!(
        unpack(&block(few), 2).map(|out| out.len()),
        Some(255 * 1000)
    );
}
