//! The Secret Service, through libsecret. The part of the system that shows Savrion's window (WebKitGTK) needs that library
//! too, so it's there. It is only loaded when somebody uses a connection.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

/// `SecretSchema` of libsecret: a name, flags, 32 pairs of a name and a type, and room for later.
#[repr(C)]
struct Schema {
    name: *const c_char,
    flags: c_int,
    attributes: [(*const c_char, c_int); 32],
    reserved: c_int,
    more: [*const c_void; 7],
}

/// `GError`.
#[repr(C)]
struct Wrong {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

type Store = unsafe extern "C" fn(
    *const Schema,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_void,
    *mut *mut Wrong,
    ...
) -> c_int;
type Lookup =
    unsafe extern "C" fn(*const Schema, *const c_void, *mut *mut Wrong, ...) -> *mut c_char;
type Clear = unsafe extern "C" fn(*const Schema, *const c_void, *mut *mut Wrong, ...) -> c_int;

struct Library {
    store: Store,
    lookup: Lookup,
    clear: Clear,
    free: unsafe extern "C" fn(*mut c_char),
    forget: unsafe extern "C" fn(*mut Wrong),
}

const ENTRY: &CStr = c"entry";

fn library() -> Result<&'static Library, String> {
    static LOADED: OnceLock<Option<Library>> = OnceLock::new();
    let load = || {
        // SAFETY: the names and the shapes of these functions are those of libsecret 0.18 and later, and of GLib. The library is
        // never unloaded.
        unsafe {
            let all = libc::dlopen(c"libsecret-1.so.0".as_ptr(), libc::RTLD_NOW);
            let find = |name: &CStr| {
                let at = (!all.is_null()).then(|| libc::dlsym(all, name.as_ptr()))?;
                (!at.is_null()).then_some(at)
            };
            Some(Library {
                store: std::mem::transmute::<*mut c_void, Store>(find(
                    c"secret_password_store_sync",
                )?),
                lookup: std::mem::transmute::<*mut c_void, Lookup>(find(
                    c"secret_password_lookup_sync",
                )?),
                clear: std::mem::transmute::<*mut c_void, Clear>(find(
                    c"secret_password_clear_sync",
                )?),
                free: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_char)>(find(
                    c"secret_password_free",
                )?),
                // From GLib, which libsecret brings along.
                forget: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut Wrong)>(find(
                    c"g_error_free",
                )?),
            })
        }
    };
    let loaded = LOADED.get_or_init(load).as_ref();
    loaded.ok_or_else(|| {
        "It isn’t there: install libsecret and a keyring, such as GNOME Keyring or KWallet.".into()
    })
}

fn schema() -> Schema {
    let mut attributes = [(null(), 0); 32];
    // 0: a text.
    attributes[0] = (ENTRY.as_ptr(), 0);
    Schema {
        name: c"app.savrion.Connection".as_ptr(),
        flags: 0,
        attributes,
        reserved: 0,
        more: [null(); 7],
    }
}

fn text(t: &[u8]) -> Result<CString, String> {
    CString::new(t).map_err(|_| "It can’t hold this.".into())
}

/// What went wrong, given back to the library.
fn told(l: &Library, wrong: *mut Wrong) -> Result<(), String> {
    if wrong.is_null() {
        return Ok(());
    }
    // SAFETY: the library made it, with a text that ends with a 0, and it's freed once.
    unsafe {
        let said = CStr::from_ptr((*wrong).message)
            .to_string_lossy()
            .into_owned();
        (l.forget)(wrong);
        Err(said)
    }
}

pub fn put(name: &str, key: &[u8]) -> Result<(), String> {
    let (l, schema, name, key) = (library()?, schema(), text(name.as_bytes())?, text(key)?);
    let mut wrong = null_mut();
    // SAFETY: all texts end with a 0, and the list of pairs ends with a null.
    unsafe {
        (l.store)(
            &schema,
            null(),
            name.as_ptr(),
            key.as_ptr(),
            null(),
            &mut wrong,
            ENTRY.as_ptr(),
            name.as_ptr(),
            null::<c_char>(),
        );
    }
    told(l, wrong)
}

pub fn get(name: &str) -> Result<Option<Vec<u8>>, String> {
    let (l, schema, name) = (library()?, schema(), text(name.as_bytes())?);
    let mut wrong = null_mut();
    // SAFETY: as above. What comes back is a text that ends with a 0, copied before it's freed.
    let found = unsafe {
        let found = (l.lookup)(
            &schema,
            null(),
            &mut wrong,
            ENTRY.as_ptr(),
            name.as_ptr(),
            null::<c_char>(),
        );
        (!found.is_null()).then(|| {
            let key = CStr::from_ptr(found).to_bytes().to_vec();
            (l.free)(found);
            key
        })
    };
    told(l, wrong).map(|()| found)
}

pub fn remove(name: &str) -> Result<(), String> {
    let (l, schema, name) = (library()?, schema(), text(name.as_bytes())?);
    let mut wrong = null_mut();
    // SAFETY: as above.
    unsafe {
        (l.clear)(
            &schema,
            null(),
            &mut wrong,
            ENTRY.as_ptr(),
            name.as_ptr(),
            null::<c_char>(),
        )
    };
    told(l, wrong)
}
