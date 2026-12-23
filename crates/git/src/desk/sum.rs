//! The number that Git gives a file in our store, without starting Git. Only to see if we have these bytes already: what goes
//! in the store still gets its number from Git.

/// SHA-1 of `blob <size>\0` and the bytes, as our store has it.
pub fn of(bytes: &[u8]) -> String {
    let head = format!("blob {}\0", bytes.len());
    let bits = (head.len() + bytes.len()) as u64 * 8;
    let mut all = Vec::with_capacity(head.len() + bytes.len() + 72);
    all.extend_from_slice(head.as_bytes());
    all.extend_from_slice(bytes);
    all.push(0x80);
    while all.len() % 64 != 56 {
        all.push(0);
    }
    all.extend_from_slice(&bits.to_be_bytes());
    let mut sum: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    for part in all.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (word, b) in words.iter_mut().zip(part.chunks_exact(4)) {
            *word = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = sum;
        for (i, word) in words.iter().enumerate() {
            let (mix, more): (u32, u32) = match i {
                0..20 => ((b & c) | (!b & d), 0x5a82_7999),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = a.rotate_left(5).wrapping_add(mix).wrapping_add(e).wrapping_add(more).wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (s, x) in sum.iter_mut().zip([a, b, c, d, e]) {
            *s = s.wrapping_add(x);
        }
    }
    sum.iter().map(|s| format!("{s:08x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_numbers_that_git_gives() {
        // `git hash-object` of nothing, and of these.
        assert_eq!(super::of(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(super::of(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }
}
