//! The number that Git gives a file in our store, without starting Git. Only to see if we have these bytes already: what goes
//! in the store still gets its number from Git.

use sha1::{Digest, Sha1};

/// SHA-1 of `blob <size>\0` and the bytes, as our store has it.
pub fn of(bytes: &[u8]) -> String {
    let mut sum = Sha1::new();
    sum.update(format!("blob {}\0", bytes.len()));
    sum.update(bytes);
    sum.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_numbers_that_git_gives() {
        // `git hash-object` of nothing, and of these.
        assert_eq!(super::of(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(super::of(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
        // With what comes before them these end just before, at and after the end of a block. And a large one.
        for (n, id) in [
            (47, "5e3bf7e629b4908cce461530c17a64365cb47303"),
            (48, "12d42395b020f44bb7710113b31f688d0ebeda7c"),
            (55, "d1985ddc2983785702b9a90effd5aff2f7cfdca4"),
            (56, "1f973e890f52da1f22fa7e5620a628bc4ee74cb3"),
            (57, "d28c6cde5a5ab0b138bd53a288c23e8c011c4171"),
            (1_000_003, "d25cf38e0b4bba6401b5c6beb380789126fc90f6"),
        ] {
            assert_eq!(super::of(&b"a".repeat(n)), id, "{n}");
        }
    }
}
