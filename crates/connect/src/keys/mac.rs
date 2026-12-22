//! The user's own keychain, with the older calls: they take plain text and lengths, and an entry made here is only given to
//! Savrion without a question. Any other program that wants it makes macOS ask the user.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Item = *const c_void;
const NOT_FOUND: i32 = -25300;
const ACCOUNT: &str = "Savrion";

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainAddGenericPassword(
        chain: *const c_void,
        service_len: u32,
        service: *const u8,
        account_len: u32,
        account: *const u8,
        key_len: u32,
        key: *const c_void,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainFindGenericPassword(
        chain: *const c_void,
        service_len: u32,
        service: *const u8,
        account_len: u32,
        account: *const u8,
        key_len: *mut u32,
        key: *mut *mut c_void,
        item: *mut Item,
    ) -> i32;
    fn SecKeychainItemModifyAttributesAndData(
        item: Item,
        attributes: *const c_void,
        len: u32,
        data: *const c_void,
    ) -> i32;
    fn SecKeychainItemFreeContent(attributes: *const c_void, data: *mut c_void) -> i32;
    fn SecKeychainItemDelete(item: Item) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(item: *const c_void);
}

struct Held(Item);
impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the keychain gave it to us, and it's given back once.
        unsafe { CFRelease(self.0) };
    }
}

fn failed(code: i32) -> String {
    format!("macOS says error {code}.")
}

fn item(name: &str) -> Result<Option<Held>, String> {
    let mut item = null();
    // SAFETY: each text goes with its own length. The key itself isn't asked for.
    let code = unsafe {
        SecKeychainFindGenericPassword(
            null(),
            name.len() as u32,
            name.as_ptr(),
            ACCOUNT.len() as u32,
            ACCOUNT.as_ptr(),
            null_mut(),
            null_mut(),
            &mut item,
        )
    };
    match code {
        0 if !item.is_null() => Ok(Some(Held(item))),
        NOT_FOUND => Ok(None),
        code => Err(failed(code)),
    }
}

pub fn put(name: &str, key: &[u8]) -> Result<(), String> {
    let (len, data) = (key.len() as u32, key.as_ptr().cast());
    // SAFETY: each text goes with its own length, and the item is held until after the call.
    let code = match item(name)? {
        Some(old) => unsafe { SecKeychainItemModifyAttributesAndData(old.0, null(), len, data) },
        None => unsafe {
            SecKeychainAddGenericPassword(
                null(),
                name.len() as u32,
                name.as_ptr(),
                ACCOUNT.len() as u32,
                ACCOUNT.as_ptr(),
                len,
                data,
                null_mut(),
            )
        },
    };
    if code == 0 { Ok(()) } else { Err(failed(code)) }
}

pub fn get(name: &str) -> Result<Option<Vec<u8>>, String> {
    let (mut len, mut data) = (0, null_mut());
    // SAFETY: each text goes with its own length. What comes back is read with its length before it's given back.
    unsafe {
        let code = SecKeychainFindGenericPassword(
            null(),
            name.len() as u32,
            name.as_ptr(),
            ACCOUNT.len() as u32,
            ACCOUNT.as_ptr(),
            &mut len,
            &mut data,
            null_mut(),
        );
        match code {
            0 if !data.is_null() => {
                let key = std::slice::from_raw_parts(data.cast::<u8>(), len as usize).to_vec();
                SecKeychainItemFreeContent(null(), data);
                Ok(Some(key))
            }
            0 | NOT_FOUND => Ok(None),
            code => Err(failed(code)),
        }
    }
}

pub fn remove(name: &str) -> Result<(), String> {
    let Some(old) = item(name)? else {
        return Ok(());
    };
    // SAFETY: held until after the call.
    match unsafe { SecKeychainItemDelete(old.0) } {
        0 | NOT_FOUND => Ok(()),
        code => Err(failed(code)),
    }
}
