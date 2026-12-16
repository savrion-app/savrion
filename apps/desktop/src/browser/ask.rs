//! What a page can ask for, and why one doesn't load. The words for it are in the interface.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows_core::HSTRING;

/// Something the page asked that waits for the user.
pub enum Asked {
    Use(
        COREWEBVIEW2_PERMISSION_KIND,
        ICoreWebView2PermissionRequestedEventArgs,
        ICoreWebView2Deferral,
    ),
    Save(
        ICoreWebView2DownloadStartingEventArgs,
        ICoreWebView2Deferral,
    ),
}

impl Asked {
    /// `path`: where a download goes. Without one it doesn't begin.
    pub fn answer(self, yes: bool, path: Option<&str>) {
        // SAFETY: on the thread of the window, with objects that we hold.
        unsafe {
            match self {
                Asked::Use(_, args, wait) => {
                    if yes {
                        let _ = args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW);
                    }
                    let _ = wait.Complete();
                }
                Asked::Save(args, wait) => {
                    let path = path.filter(|p| yes && !p.is_empty()).map(HSTRING::from);
                    if !path.is_some_and(|p| args.SetResultFilePath(&p).is_ok()) {
                        let _ = args.SetCancel(true);
                    }
                    let _ = wait.Complete();
                }
            }
        }
    }
}

/// None: always no, without a question.
pub fn wish(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<&'static str> {
    Some(match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "place",
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "sensors",
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "midi",
        _ => return None,
    })
}

pub fn reason(why: COREWEBVIEW2_WEB_ERROR_STATUS) -> &'static str {
    match why {
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
        | COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "nobody",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "slow",
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "cut",
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "name",
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => "answer",
        _ => "other",
    }
}
