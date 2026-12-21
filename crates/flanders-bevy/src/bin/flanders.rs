//! Windows desktop entry point: starts the game without a command window and keeps what it
//! prints in a log. The game executable remains usable from a terminal.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
fn main() -> std::process::ExitCode {
    match windows::launch() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            windows::show_error(&message);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This launcher is for Windows. Start flanders-bevy on this platform.");
}

#[cfg(target_os = "windows")]
mod windows {
    use std::{
        env, fs,
        os::windows::process::CommandExt,
        path::{Path, PathBuf},
        process::{Command, Stdio},
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    /// How many logs of earlier starts are kept.
    const KEPT_LOGS: usize = 10;

    pub fn launch() -> Result<(), String> {
        let launcher = env::current_exe().map_err(|error| error.to_string())?;
        let directory = launcher
            .parent()
            .ok_or("Could not locate the Flanders folder.")?;
        let game = directory.join("flanders-bevy.exe");
        if !game.is_file() {
            return Err(
                "Some Flanders files are missing. Run Flanders Setup again or extract the entire portable ZIP."
                    .into(),
            );
        }

        let logs = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
            .join("Flanders")
            .join("Logs");
        fs::create_dir_all(&logs)
            .map_err(|error| format!("Could not create the Flanders log folder.\n\n{error}"))?;
        prune(&logs);
        let path = logs.join(format!("flanders-{}.log", std::process::id()));
        let log = fs::File::create(&path)
            .map_err(|error| format!("Could not open the Flanders log.\n\n{error}"))?;
        let errors = log.try_clone().map_err(|error| error.to_string())?;
        let status = Command::new(game)
            .args(env::args_os().skip(1))
            .current_dir(directory)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(errors)
            .status()
            .map_err(|error| format!("Could not open Flanders.\n\n{error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "Flanders closed unexpectedly ({status}).\n\nLog: {}",
                path.display()
            ))
        }
    }

    /// Removes all but the newest logs, so they do not pile up.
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
            fn MessageBoxW(
                window: *mut std::ffi::c_void,
                text: *const u16,
                caption: *const u16,
                style: u32,
            ) -> i32;
        }
        // The strings are nul terminated and live until the dialog closes.
        unsafe { MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), 0x10) };
    }
}
