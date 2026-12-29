#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod composite;
mod config;
#[cfg(windows)]
mod graphics;
#[cfg(windows)]
mod icons;
mod layout;
#[cfg(windows)]
mod metrics;
#[cfg(windows)]
mod native;
fn main() {
    #[cfg(windows)]
    native::run();
    #[cfg(not(windows))]
    eprintln!("Porta requires Windows 10 or later.");
}
