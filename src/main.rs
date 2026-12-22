//! `monitor-recursos`: analiza el consumo de CPU, RAM y GPU y dice qué proceso
//! está usando la mayor parte de cada recurso.

mod cli;
mod gpu;
mod model;
mod monitor;
mod report;
mod util;
mod verdict;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;
use std::time::Duration;

use cli::{Command, Options};
use report::Palette;

fn main() -> ExitCode {
    ExitCode::from(run())
}

fn run() -> u8 {
    let command = match cli::parse_args(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("Error: {error}");
            eprintln!(
                "Prueba con «{} --help» para ver las opciones.",
                cli::BIN_NAME
            );
            return 2;
        }
    };

    match command {
        Command::Help => {
            write_or_ignore(&cli::help_text());
            0
        }
        Command::Version => {
            write_or_ignore(&format!(
                "{} {}\n",
                cli::BIN_NAME,
                env!("CARGO_PKG_VERSION")
            ));
            0
        }
        Command::Run(options) => run_monitor(options),
    }
}

fn run_monitor(options: Options) -> u8 {
    let interval = Duration::from_millis(options.interval_ms);
    let stdout_is_terminal = io::stdout().is_terminal();
    let palette = Palette::new(options.color, stdout_is_terminal);
    if palette.enabled() {
        report::enable_ansi_support();
    }
    let clear_screen = options.watch && stdout_is_terminal && !options.json;

    loop {
        let snapshot = monitor::collect_snapshot(interval, options.top);

        let output = if options.json {
            // En modo --watch se emite una línea JSON compacta por muestra.
            match report::render_json(&snapshot, !options.watch) {
                Ok(json) => format!("{json}\n"),
                Err(error) => {
                    eprintln!("Error al serializar la instantánea en JSON: {error}");
                    return 1;
                }
            }
        } else {
            report::render_text(&snapshot, &palette, clear_screen)
        };

        if let Err(error) = write_stdout(&output) {
            if error.kind() == io::ErrorKind::BrokenPipe {
                // La salida se cerró (por ejemplo, al canalizar a `head`): fin normal.
                return 0;
            }
            eprintln!("Error al escribir en la salida: {error}");
            return 1;
        }

        if !options.watch {
            break;
        }
    }

    0
}

fn write_stdout(text: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(text.as_bytes())?;
    stdout.flush()
}

fn write_or_ignore(text: &str) {
    let _ = write_stdout(text);
}
