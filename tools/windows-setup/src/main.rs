//! The window people see when they install Sassy Player.
//!
//! The NSIS setup inside does the real work, silently. This program only draws.
//! With `/S` it hands everything to that setup, for scripts and app updates.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod scene;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod view;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    let code = match engine::unattended() {
        Some(result) => result.unwrap_or(2),
        // Very old graphics drivers: fall back to the plain setup windows.
        None if view::run().is_err() => engine::plain().unwrap_or(2),
        None => 0,
    };
    std::process::ExitCode::from(code.clamp(0, 255) as u8)
}

#[cfg(not(windows))]
fn main() {}
