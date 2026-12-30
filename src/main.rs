#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(windows)]
mod app_icon;
mod composite;
mod config;
#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod graphics;
mod i18n;
#[cfg(windows)]
mod icons;
mod layout;
mod manager_layout;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod metrics;
#[cfg(windows)]
mod native;
mod reorder;
#[cfg(windows)]
mod resident;
#[cfg(windows)]
mod scene;
#[cfg(windows)]
mod startup;
fn main() {
    #[cfg(windows)]
    native::run();
    #[cfg(not(windows))]
    eprintln!("Porta requires Windows 10 or later.");
}
