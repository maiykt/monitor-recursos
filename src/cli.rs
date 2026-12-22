//! Análisis de los argumentos de línea de comandos.
//!
//! El analizador es manual para mantener el proyecto ligero y sin dependencias
//! adicionales.

use std::fmt;

/// Nombre con el que se muestra el programa.
pub const BIN_NAME: &str = "monitor-recursos";
/// Número de procesos que se muestran por recurso si no se indica otra cosa.
pub const DEFAULT_TOP: usize = 5;
/// Periodo de muestreo por defecto, en milisegundos.
pub const DEFAULT_INTERVAL_MS: u64 = 1000;
/// Periodo de muestreo mínimo (sysinfo necesita al menos 200 ms para la CPU).
pub const MIN_INTERVAL_MS: u64 = 200;
/// Periodo de muestreo máximo.
pub const MAX_INTERVAL_MS: u64 = 60_000;
/// Número máximo de procesos que se pueden pedir con `--top`.
pub const MAX_TOP: usize = 50;

/// Cuándo usar colores ANSI en la salida de texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

/// Opciones de ejecución del monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub top: usize,
    pub interval_ms: u64,
    pub watch: bool,
    pub json: bool,
    pub color: ColorMode,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            top: DEFAULT_TOP,
            interval_ms: DEFAULT_INTERVAL_MS,
            watch: false,
            json: false,
            color: ColorMode::Auto,
        }
    }
}

/// Acción que debe realizar el programa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Run(Options),
    Help,
    Version,
}

/// Error de uso: argumento desconocido, valor inválido o valor ausente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    pub message: String,
}

impl CliError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CliError {}

/// Interpreta los argumentos (sin incluir el nombre del programa).
pub fn parse_args<I, S>(args: I) -> Result<Command, CliError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut options = Options::default();
    let mut iter = args.into_iter().map(|arg| arg.as_ref().to_string());

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "-V" | "--version" => return Ok(Command::Version),
            "-w" | "--watch" => options.watch = true,
            "--json" => options.json = true,
            "-n" | "--top" => {
                let value = next_value(&mut iter, "--top")?;
                options.top = parse_top(&value)?;
            }
            "-i" | "--interval" => {
                let value = next_value(&mut iter, "--interval")?;
                options.interval_ms = parse_interval(&value)?;
            }
            "--color" => {
                let value = next_value(&mut iter, "--color")?;
                options.color = parse_color(&value)?;
            }
            other => {
                if let Some(value) = other.strip_prefix("--top=") {
                    options.top = parse_top(value)?;
                } else if let Some(value) = other.strip_prefix("--interval=") {
                    options.interval_ms = parse_interval(value)?;
                } else if let Some(value) = other.strip_prefix("--color=") {
                    options.color = parse_color(value)?;
                } else {
                    return Err(CliError::new(format!("opción no reconocida: «{other}»")));
                }
            }
        }
    }

    Ok(Command::Run(options))
}

fn next_value<I>(iter: &mut I, option: &str) -> Result<String, CliError>
where
    I: Iterator<Item = String>,
{
    iter.next()
        .ok_or_else(|| CliError::new(format!("falta el valor para {option}")))
}

fn parse_top(value: &str) -> Result<usize, CliError> {
    let parsed: usize = value.parse().map_err(|_| {
        CliError::new(format!(
            "valor no válido para --top: «{value}» (se espera un número entero)"
        ))
    })?;
    if !(1..=MAX_TOP).contains(&parsed) {
        return Err(CliError::new(format!(
            "--top debe estar entre 1 y {MAX_TOP} (recibido: {parsed})"
        )));
    }
    Ok(parsed)
}

fn parse_interval(value: &str) -> Result<u64, CliError> {
    let parsed: u64 = value.parse().map_err(|_| {
        CliError::new(format!(
            "valor no válido para --interval: «{value}» (se espera un número entero de milisegundos)"
        ))
    })?;
    if !(MIN_INTERVAL_MS..=MAX_INTERVAL_MS).contains(&parsed) {
        return Err(CliError::new(format!(
            "--interval debe estar entre {MIN_INTERVAL_MS} y {MAX_INTERVAL_MS} ms (recibido: {parsed})"
        )));
    }
    Ok(parsed)
}

fn parse_color(value: &str) -> Result<ColorMode, CliError> {
    match value.to_ascii_lowercase().as_str() {
        "auto" => Ok(ColorMode::Auto),
        "always" | "siempre" => Ok(ColorMode::Always),
        "never" | "nunca" => Ok(ColorMode::Never),
        _ => Err(CliError::new(format!(
            "modo de color no válido: «{value}» (usa auto, always o never)"
        ))),
    }
}

/// Texto de ayuda que se muestra con `--help`.
pub fn help_text() -> String {
    format!(
        "\
{BIN_NAME} {version}
Analiza el consumo de CPU, RAM y GPU y dice qué proceso está usando la mayor parte.

USO:
    {BIN_NAME} [OPCIONES]

OPCIONES:
    -n, --top <N>          Número de procesos a mostrar por recurso (1-{MAX_TOP}, por defecto {DEFAULT_TOP})
    -i, --interval <MS>    Periodo de muestreo en milisegundos ({MIN_INTERVAL_MS}-{MAX_INTERVAL_MS}, por defecto {DEFAULT_INTERVAL_MS})
    -w, --watch            Actualiza la información continuamente (Ctrl+C para salir)
        --json             Muestra la instantánea en JSON (con --watch, una línea JSON por muestra)
        --color <MODO>     auto | always | never (por defecto: auto)
    -h, --help             Muestra esta ayuda
    -V, --version          Muestra la versión

EJEMPLOS:
    {BIN_NAME}
    {BIN_NAME} --top 10 --interval 500
    {BIN_NAME} --watch --top 3
    {BIN_NAME} --json --top 3 > informe.json

NOTAS:
    * Los porcentajes de CPU y RAM son relativos al total del sistema.
    * El uso de GPU es el del motor más ocupado (3D, copia, vídeo, etc.).
    * El análisis de GPU solo está disponible en Windows; en otros sistemas
      se muestra como «no disponible».
",
        version = env!("CARGO_PKG_VERSION"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valores_por_defecto() {
        let command = parse_args(Vec::<&str>::new()).expect("debe interpretar los argumentos");
        assert_eq!(command, Command::Run(Options::default()));
    }

    #[test]
    fn opciones_largas_y_con_igual() {
        let command = parse_args(["--top", "3", "--interval=500", "--json", "--color", "never"])
            .expect("debe interpretar los argumentos");
        assert_eq!(
            command,
            Command::Run(Options {
                top: 3,
                interval_ms: 500,
                watch: false,
                json: true,
                color: ColorMode::Never,
            })
        );
    }

    #[test]
    fn opciones_cortas() {
        let command = parse_args(["-w", "-n", "2", "-i", "250"]).expect("debe interpretar");
        assert_eq!(
            command,
            Command::Run(Options {
                top: 2,
                interval_ms: 250,
                watch: true,
                json: false,
                color: ColorMode::Auto,
            })
        );
    }

    #[test]
    fn ayuda_y_version() {
        assert_eq!(parse_args(["-h"]), Ok(Command::Help));
        assert_eq!(parse_args(["--help"]), Ok(Command::Help));
        assert_eq!(parse_args(["-V"]), Ok(Command::Version));
        assert_eq!(parse_args(["--version"]), Ok(Command::Version));
    }

    #[test]
    fn color_always_y_siempre() {
        assert_eq!(
            parse_args(["--color=always"]),
            parse_args(["--color", "siempre"])
        );
        assert_eq!(
            parse_args(["--color=never"]),
            parse_args(["--color", "nunca"])
        );
    }

    #[test]
    fn errores_de_uso() {
        assert!(parse_args(["--desconocido"]).is_err());
        assert!(parse_args(["--top"]).is_err());
        assert!(parse_args(["--top", "0"]).is_err());
        assert!(parse_args(["--top", "51"]).is_err());
        assert!(parse_args(["--top", "abc"]).is_err());
        assert!(parse_args(["--interval", "50"]).is_err());
        assert!(parse_args(["--interval", "60001"]).is_err());
        assert!(parse_args(["--color", "rosa"]).is_err());
    }

    #[test]
    fn la_ayuda_menciona_las_opciones() {
        let help = help_text();
        assert!(help.contains("--top"));
        assert!(help.contains("--interval"));
        assert!(help.contains("--watch"));
        assert!(help.contains("--json"));
        assert!(help.contains("--color"));
    }
}
