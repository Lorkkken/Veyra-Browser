#![windows_subsystem = "windows"]

mod animation;
mod app;
mod defaults;
mod downloads;
mod engine;
mod home;
mod importer;
mod navigation;
mod new_tab;
mod privacy;
mod settings;
mod suggestions;
mod tabs;
mod theme;
mod ui;
mod updates;
mod window;

use std::process::ExitCode;

fn main() -> ExitCode {
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            window::show_error(&error);
            ExitCode::FAILURE
        }
    }
}
