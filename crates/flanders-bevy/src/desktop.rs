//! Windows desktop manners, shared by the game and its launcher (src/bin/flanders.rs): neither opens a command window.
//! What the game prints goes to the terminal it was started from, or to where its starter sends it, and otherwise to a
//! log. What the player has to know without a terminal comes in a message box.

use std::{
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
};

/// How many logs of earlier starts are kept.
const KEPT_LOGS: usize = 10;

type Handle = *mut c_void;

/// A new log for this process, after removing all but the newest ones so they do not pile up.
pub fn new_log() -> Result<(PathBuf, fs::File), String> {
    let logs = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Flanders")
        .join("Logs");
    fs::create_dir_all(&logs)
        .map_err(|error| format!("Could not create the Flanders log folder.\n\n{error}"))?;
    prune(&logs);
    let path = logs.join(format!("flanders-{}.log", std::process::id()));
    let log = fs::File::create(&path)
        .map_err(|error| format!("Could not open the Flanders log.\n\n{error}"))?;
    Ok((path, log))
}

fn prune(logs: &Path) {
    let Ok(entries) = fs::read_dir(logs) else {
        return;
    };
    let mut found: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "log"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in found.into_iter().skip(KEPT_LOGS - 1) {
        let _ = fs::remove_file(path);
    }
}

pub fn show_error(message: &str) {
    let message: Vec<u16> = message.encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "Flanders".encode_utf16().chain([0]).collect();
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: Handle, text: *const u16, caption: *const u16, style: u32) -> i32;
    }
    // The strings are nul terminated and live until the dialog closes.
    unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), 0x10) };
}

/// Finds a place for what the game prints. Returns the log when there is neither a terminal nor a starter that reads
/// along: then nobody sees an error unless the game shows it.
#[allow(dead_code)] // the launcher prints nothing
pub fn settle_output() -> Option<PathBuf> {
    use std::os::windows::io::IntoRawHandle;

    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
    const FILE_TYPE_DISK: u32 = 1;
    const FILE_TYPE_CHAR: u32 = 2;
    const FILE_TYPE_PIPE: u32 = 3;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(process: u32) -> i32;
        fn GetStdHandle(which: u32) -> Handle;
        fn SetStdHandle(which: u32, handle: Handle) -> i32;
        fn GetFileType(handle: Handle) -> u32;
        fn WriteFile(file: Handle, bytes: *const u8, count: u32, written: *mut u32, overlapped: Handle) -> i32;
    }
    // Of a terminal that is gone (the game that started this one has ended) the handle is left, but it takes nothing.
    let works = |which| unsafe {
        let handle = GetStdHandle(which);
        if handle.is_null() || handle as isize == -1 {
            return false;
        }
        match GetFileType(handle) {
            0 => false,
            FILE_TYPE_CHAR => {
                let mut written = 0;
                WriteFile(handle, [].as_ptr(), 0, &mut written, std::ptr::null_mut()) != 0
            }
            _ => true,
        }
    };
    // SAFETY: plain calls on this process's own handles, before any other thread is started. A handle that is put in
    // place is never closed.
    let attached = unsafe {
        let given = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|which| (which, GetStdHandle(which)));
        let attached = AttachConsole(ATTACH_PARENT_PROCESS) != 0;
        // That puts the terminal in the place of a file or program the output was sent to.
        for (which, handle) in given {
            if matches!(GetFileType(handle), FILE_TYPE_DISK | FILE_TYPE_PIPE) {
                SetStdHandle(which, handle);
            }
        }
        attached
    };
    let missing: Vec<u32> = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().filter(|&which| !works(which)).collect();
    if missing.is_empty() {
        return None;
    }
    if attached && let Ok(terminal) = fs::OpenOptions::new().read(true).write(true).open("CONOUT$") {
        let handle = terminal.into_raw_handle();
        for which in missing {
            unsafe { SetStdHandle(which, handle) };
        }
        return None;
    }
    let alone = missing.len() == 2;
    let (path, log) = new_log().ok()?;
    let handle = log.into_raw_handle();
    for which in missing {
        unsafe { SetStdHandle(which, handle) };
    }
    alone.then_some(path)
}
