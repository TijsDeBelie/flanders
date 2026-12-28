//! Windows desktop entry point: starts the game and keeps what it prints in a log. It says so when the game ends
//! unexpectedly. Players know it as `Belfry.exe`; copies from before the game had that name also have it as `Flanders.exe`,
//! which their shortcuts open.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "windows")]
#[path = "../desktop.rs"]
mod desktop;

#[cfg(target_os = "windows")]
fn main() -> std::process::ExitCode {
    match launch() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(message) => {
            desktop::show_error(&message);
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("This launcher is for Windows. Start flanders-bevy on this platform.");
}

#[cfg(target_os = "windows")]
fn launch() -> Result<(), String> {
    use std::{
        env,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let launcher = env::current_exe().map_err(|error| error.to_string())?;
    let directory = launcher
        .parent()
        .ok_or("Could not locate the Belfry folder.")?;
    let game = directory.join("flanders-bevy.exe");
    if !game.is_file() {
        return Err(
            "Some Belfry files are missing. Run Belfry Setup again or extract the entire portable ZIP."
                .into(),
        );
    }
    let (path, log) = desktop::new_log()?;
    let errors = log.try_clone().map_err(|error| error.to_string())?;
    let status = Command::new(game)
        .args(env::args_os().skip(1))
        .current_dir(directory)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(errors)
        .status()
        .map_err(|error| format!("Could not open Belfry.\n\n{error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "Belfry closed unexpectedly ({status}).\n\nLog: {}",
            path.display()
        ))
    }
}
