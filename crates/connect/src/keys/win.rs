//! Credential Manager. The entry stays on this computer: it doesn't go along with an account of a company.

use std::ptr::{null_mut, slice_from_raw_parts};
use windows_sys::Win32::Foundation::{ERROR_NOT_FOUND, GetLastError};
use windows_sys::Win32::Security::Credentials::*;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn failed() -> String {
    // SAFETY: only reads the last error of this thread.
    format!("Windows says error {}.", unsafe { GetLastError() })
}

pub fn put(name: &str, key: &[u8]) -> Result<(), String> {
    let (mut target, mut user) = (wide(name), wide("Savrion"));
    let mut blob = key.to_vec();
    let mut c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: user.as_mut_ptr(),
        // SAFETY: every other field is a number or a pointer, and 0 means that it isn't there.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: all texts end with a 0 and live until after the call, and the length is that of the key.
    let ok = unsafe { CredWriteW(&mut c, 0) } != 0;
    let why = if ok { Ok(()) } else { Err(failed()) };
    blob.fill(0);
    why
}

pub fn get(name: &str) -> Result<Option<Vec<u8>>, String> {
    let (target, mut found) = (wide(name), null_mut::<CREDENTIALW>());
    // SAFETY: the name ends with a 0. What Windows gives is read before it's given back, with its own length.
    unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
            return match GetLastError() {
                ERROR_NOT_FOUND => Ok(None),
                _ => Err(failed()),
            };
        }
        let c = &*found;
        let key = match c.CredentialBlob.is_null() {
            true => vec![],
            false => {
                (*slice_from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)).to_vec()
            }
        };
        CredFree(found.cast());
        Ok(Some(key))
    }
}

pub fn remove(name: &str) -> Result<(), String> {
    let target = wide(name);
    // SAFETY: the name ends with a 0.
    unsafe {
        match CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) != 0
            || GetLastError() == ERROR_NOT_FOUND
        {
            true => Ok(()),
            false => Err(failed()),
        }
    }
}
