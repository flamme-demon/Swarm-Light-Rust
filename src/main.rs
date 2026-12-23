// Sous Windows, la fenêtre s'ouvre sans console derrière elle.
#![cfg_attr(feature = "gui", windows_subsystem = "windows")]

use std::process::ExitCode;

mod cli;
#[cfg(feature = "gui")]
mod window;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    if args.is_empty() {
        return open_window();
    }
    #[cfg(all(windows, feature = "gui"))]
    peripheriques_linux::windows::attach_console();
    match cli::run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "gui")]
fn open_window() -> ExitCode {
    window::open();
    ExitCode::SUCCESS
}

#[cfg(not(feature = "gui"))]
fn open_window() -> ExitCode {
    eprintln!("version compilée sans fenêtre : lancez « aide » pour la ligne de commande");
    ExitCode::from(2)
}
