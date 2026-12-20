//! macOS and Linux: not yet. `source()` is None there, so none of this is ever asked.

use std::fs::File;
use std::io;
use std::path::Path;

#[allow(dead_code)]
pub enum Miss {
    Missing,
    Away,
    Broken,
    Wrong,
    Kept(io::Error),
}

pub struct Sum;

impl Sum {
    pub fn new() -> Option<Sum> {
        None
    }
    pub fn add(&mut self, _: &[u8]) {}
    pub fn done(self) -> Option<[u8; 32]> {
        None
    }
}

pub fn hex(_: &[u8]) -> String {
    String::new()
}

pub fn sum_of(_: &mut File) -> io::Result<String> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn signed(_: &str, _: &[u8], _: &str) -> bool {
    false
}

pub fn free(_: &Path) -> Option<u64> {
    None
}

pub fn get(_: &str, _: impl FnMut(&[u8]) -> io::Result<()>) -> Result<(), Miss> {
    Err(Miss::Broken)
}
