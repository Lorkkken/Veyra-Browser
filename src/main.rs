#![windows_subsystem = "windows"]

mod animation;
mod app;
mod downloads;
mod engine;
mod navigation;
mod new_tab;
mod settings;
mod tabs;
mod theme;
mod ui;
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
