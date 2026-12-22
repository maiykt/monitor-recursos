//! Presentación de la instantánea: informe de texto con colores y salida JSON.

use chrono::DateTime;

use crate::cli::ColorMode;
use crate::model::Snapshot;
use crate::util::{clamp_percent, format_bytes};

/// Ancho de la barra de progreso del resumen.
const BAR_WIDTH: usize = 20;
/// Ancho de las barras de las listas de procesos.
const BAR_WIDTH_SMALL: usize = 18;
const MIN_NAME_WIDTH: usize = 12;
const MAX_NAME_WIDTH: usize = 26;
/// Longitud visible (sin códigos ANSI) del prefijo de cada línea del resumen.
const SUMMARY_PREFIX_PLAIN: &str = "  CPU  ░░░░░░░░░░░░░░░░░░░░ 100.0 %   ";

/// Paleta que aplica (o no) códigos de color ANSI.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    enabled: bool,
}

impl Palette {
    /// Decide si se usan colores según el modo elegido y si la salida es una terminal.
    pub fn new(mode: ColorMode, stdout_is_terminal: bool) -> Self {
        let enabled = match mode {
            ColorMode::Always => true,
            ColorMode::Never => false,
            ColorMode::Auto => stdout_is_terminal && std::env::var_os("NO_COLOR").is_none(),
        };
        Self { enabled }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.enabled {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }

    fn bold(&self, text: &str) -> String {
        self.paint("1", text)
    }

    fn dim(&self, text: &str) -> String {
        self.paint("2", text)
    }

    fn title(&self, text: &str) -> String {
        self.paint("1;36", text)
    }

    fn good(&self, text: &str) -> String {
        self.paint("32", text)
    }

    fn warn(&self, text: &str) -> String {
        self.paint("33", text)
    }

    /// Barra de progreso de `width` caracteres, coloreada según el porcentaje.
    fn bar(&self, percent: f32, width: usize) -> String {
        let percent = clamp_percent(percent);
        let filled = (((percent / 100.0) * width as f32).round() as usize).min(width);
        let raw = format!("{}{}", "█".repeat(filled), "░".repeat(width - filled));
        let code = if percent >= 80.0 {
            "31"
        } else if percent >= 50.0 {
            "33"
        } else {
            "32"
        };
        self.paint(code, &raw)
    }
}

/// Activa el procesamiento de secuencias ANSI en la consola de Windows.
///
/// En Windows Terminal y en la mayoría de consolas modernas ya está activo,
/// pero en consolas antiguas es necesario pedirlo explícitamente.
#[cfg(windows)]
pub fn enable_ansi_support() {
    use windows::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, CONSOLE_MODE,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
    };

    // SAFETY: solo se usan identificadores de la consola estándar de salida.
    unsafe {
        let Ok(handle) = GetStdHandle(STD_OUTPUT_HANDLE) else {
            return;
        };
        let mut mode = CONSOLE_MODE(0);
        if GetConsoleMode(handle, &mut mode).is_ok() {
            let new_mode = CONSOLE_MODE(mode.0 | ENABLE_VIRTUAL_TERMINAL_PROCESSING.0);
            let _ = SetConsoleMode(handle, new_mode);
        }
    }
}

/// En otros sistemas no hay nada que activar.
#[cfg(not(windows))]
pub fn enable_ansi_support() {}

/// Serializa la instantánea como JSON (compacto o con sangría).
pub fn render_json(snapshot: &Snapshot, pretty: bool) -> Result<String, serde_json::Error> {
    if pretty {
        serde_json::to_string_pretty(snapshot)
    } else {
        serde_json::to_string(snapshot)
    }
}

/// Construye el informe de texto completo.
///
/// Si `clear_screen` es `true`, el texto empieza con la secuencia ANSI que
/// limpia la pantalla (se usa en el modo `--watch`).
pub fn render_text(snapshot: &Snapshot, palette: &Palette, clear_screen: bool) -> String {
    let mut out = String::new();
    if clear_screen {
        out.push_str("\x1b[2J\x1b[3J\x1b[H");
    }

    render_header(&mut out, snapshot, palette);
    render_summary(&mut out, snapshot, palette);
    render_top_lists(&mut out, snapshot, palette);
    render_conclusion(&mut out, snapshot, palette);
    out
}

fn render_header(out: &mut String, snapshot: &Snapshot, palette: &Palette) {
    out.push('\n');
    out.push_str(&format!(
        "  {}\n",
        palette.title(&format!("MONITOR DE RECURSOS · {}", snapshot.host.hostname))
    ));
    out.push_str(&format!(
        "  {}\n\n",
        palette.dim(&format!(
            "{} · {}",
            snapshot.host.os,
            pretty_timestamp(&snapshot.timestamp)
        ))
    ));
}

fn render_summary(out: &mut String, snapshot: &Snapshot, palette: &Palette) {
    out.push_str(&format!("  {}\n", palette.bold("RESUMEN")));

    let summary_line = |label: &str, percent: f32| -> String {
        format!(
            "  {} {} {:>5.1} %   ",
            palette.bold(&format!("{label:<4}")),
            palette.bar(percent, BAR_WIDTH),
            percent
        )
    };

    // CPU
    let cpu_line = summary_line("CPU", snapshot.cpu.usage_percent);
    out.push_str(&format!(
        "{cpu_line}{}\n",
        palette.dim(&format!(
            "{} · {} hilos",
            snapshot.host.cpu_model, snapshot.cpu.logical_cpus
        ))
    ));

    // RAM
    let ram_line = summary_line("RAM", snapshot.ram.usage_percent);
    let mut ram_detail = format!(
        "{} / {}",
        format_bytes(snapshot.ram.used_bytes),
        format_bytes(snapshot.ram.total_bytes)
    );
    if snapshot.ram.swap_total_bytes > 0 {
        ram_detail.push_str(&format!(
            " · swap {} / {}",
            format_bytes(snapshot.ram.swap_used_bytes),
            format_bytes(snapshot.ram.swap_total_bytes)
        ));
    }
    out.push_str(&format!("{ram_line}{}\n", palette.dim(&ram_detail)));

    // GPU
    let gpu_indent = " ".repeat(SUMMARY_PREFIX_PLAIN.chars().count());
    if snapshot.gpu.available {
        let gpu_line = summary_line("GPU", snapshot.gpu.usage_percent.unwrap_or(0.0));
        let adapter_names = if snapshot.gpu.adapters.is_empty() {
            "GPU".to_string()
        } else {
            snapshot
                .gpu
                .adapters
                .iter()
                .map(|adapter| adapter.name.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        };
        out.push_str(&format!("{gpu_line}{}\n", palette.dim(&adapter_names)));

        let mut memory_parts: Vec<String> = Vec::new();
        match (
            snapshot.gpu.dedicated_memory_used_bytes,
            snapshot.gpu.dedicated_memory_total_bytes,
        ) {
            (Some(used), Some(total)) if total >= used => memory_parts.push(format!(
                "VRAM dedicada: {} / {}",
                format_bytes(used),
                format_bytes(total)
            )),
            // En algunas GPU integradas los contadores PDH superan la VRAM que
            // declara DXGI; en ese caso mostrar «usado / total» sería incoherente.
            (Some(used), _) => {
                memory_parts.push(format!("VRAM dedicada en uso: {}", format_bytes(used)));
            }
            _ => {}
        }
        if let Some(shared) = snapshot.gpu.shared_memory_used_bytes {
            memory_parts.push(format!("memoria compartida: {}", format_bytes(shared)));
        }
        if !memory_parts.is_empty() {
            out.push_str(&format!(
                "{gpu_indent}{}\n",
                palette.dim(&memory_parts.join(" · "))
            ));
        }
        if let Some(note) = &snapshot.gpu.note {
            out.push_str(&format!("{gpu_indent}{}\n", palette.dim(note)));
        }
    } else {
        let note = snapshot
            .gpu
            .note
            .clone()
            .unwrap_or_else(|| "no hay datos disponibles".to_string());
        out.push_str(&format!(
            "  {} {}\n",
            palette.bold(&format!("{:<4}", "GPU")),
            palette.dim(&format!("no disponible · {note}"))
        ));
    }
    out.push('\n');
}

fn render_top_lists(out: &mut String, snapshot: &Snapshot, palette: &Palette) {
    let name_width = process_name_width(snapshot);
    let total = snapshot.total_processes;

    // TOP CPU
    push_section_header(
        out,
        palette,
        &format!("TOP CPU · {} de {total} procesos", snapshot.top_cpu.len()),
    );
    if snapshot.top_cpu.is_empty() {
        out.push_str(&format!(
            "    {}\n",
            palette.dim("Sin actividad de CPU apreciable.")
        ));
    } else {
        for (index, process) in snapshot.top_cpu.iter().enumerate() {
            out.push_str(&format!(
                "  {} {}  {:<11} {:>5.1} %  {}\n",
                palette.dim(&format!("{:>2}.", index + 1)),
                fit_name(&process.name, name_width),
                format!("PID {}", process.pid),
                process.cpu_percent,
                palette.bar(process.cpu_percent, BAR_WIDTH_SMALL),
            ));
        }
    }

    // TOP RAM
    push_section_header(
        out,
        palette,
        &format!("TOP RAM · {} de {total} procesos", snapshot.top_ram.len()),
    );
    if snapshot.top_ram.is_empty() {
        out.push_str(&format!(
            "    {}\n",
            palette.dim("No hay procesos con memoria residente apreciable.")
        ));
    } else {
        for (index, process) in snapshot.top_ram.iter().enumerate() {
            out.push_str(&format!(
                "  {} {}  {:<11} {:>10}  {:>5.1} %  {}\n",
                palette.dim(&format!("{:>2}.", index + 1)),
                fit_name(&process.name, name_width),
                format!("PID {}", process.pid),
                format_bytes(process.ram_bytes),
                process.ram_percent,
                palette.bar(process.ram_percent, BAR_WIDTH_SMALL),
            ));
        }
    }

    // TOP GPU
    push_section_header(
        out,
        palette,
        &format!(
            "TOP GPU · {} de {total} procesos · uso y memoria de GPU",
            snapshot.top_gpu.len()
        ),
    );
    if !snapshot.gpu.available {
        let note = snapshot
            .gpu
            .note
            .clone()
            .unwrap_or_else(|| "no hay datos de GPU disponibles".to_string());
        out.push_str(&format!(
            "    {}\n",
            palette.dim(&format!("GPU no disponible: {note}"))
        ));
    } else if snapshot.top_gpu.is_empty() {
        out.push_str(&format!(
            "    {}\n",
            palette.dim("Ningún proceso está usando la GPU ahora mismo.")
        ));
    } else {
        for (index, process) in snapshot.top_gpu.iter().enumerate() {
            out.push_str(&format!(
                "  {} {}  {:<11} {:>5.1} %  {}  {}\n",
                palette.dim(&format!("{:>2}.", index + 1)),
                fit_name(&process.name, name_width),
                format!("PID {}", process.pid),
                process.gpu_percent,
                palette.bar(process.gpu_percent, BAR_WIDTH_SMALL),
                palette.dim(&format!(
                    "mem. GPU: {}",
                    format_bytes(process.gpu_memory_bytes)
                )),
            ));
        }
    }
    out.push('\n');
}

fn render_conclusion(out: &mut String, snapshot: &Snapshot, palette: &Palette) {
    let verdict = &snapshot.verdict;
    push_section_header(out, palette, "CONCLUSIÓN");

    let arrow = if verdict.low_load {
        palette.good("▶")
    } else {
        palette.warn("▶")
    };
    out.push_str(&format!("  {arrow} {}\n", palette.bold(&verdict.headline)));
    out.push_str(&format!("    {}\n", verdict.explanation));

    for finding in &verdict.findings {
        if finding.resource == verdict.dominant_resource {
            continue;
        }
        let label = finding.resource.label();
        let line = match finding.usage_percent {
            Some(usage) => format!(
                "{label} ({usage:.1} %): {}",
                lowercase_first(&finding.message)
            ),
            None => format!("{label}: {}", lowercase_first(&finding.message)),
        };
        out.push_str(&format!("    {} {}\n", palette.dim("·"), line));
    }
    out.push('\n');
}

fn push_section_header(out: &mut String, palette: &Palette, title: &str) {
    out.push_str(&format!("  {}\n", palette.bold(title)));
}

/// Ancho de la columna de nombres: se adapta a los procesos mostrados.
fn process_name_width(snapshot: &Snapshot) -> usize {
    let longest = snapshot
        .top_cpu
        .iter()
        .chain(snapshot.top_ram.iter())
        .chain(snapshot.top_gpu.iter())
        .map(|process| process.name.chars().count())
        .max()
        .unwrap_or(0);
    longest.clamp(MIN_NAME_WIDTH, MAX_NAME_WIDTH)
}

/// Recorta un nombre demasiado largo añadiendo un carácter de elipsis.
fn fit_name(name: &str, width: usize) -> String {
    if name.chars().count() <= width {
        name.to_string()
    } else {
        let mut fitted: String = name.chars().take(width.saturating_sub(1)).collect();
        fitted.push('…');
        fitted
    }
}

/// Pone en minúscula la primera letra de una frase.
fn lowercase_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Convierte la marca de tiempo RFC 3339 en una fecha local legible.
fn pretty_timestamp(timestamp: &str) -> String {
    DateTime::parse_from_rfc3339(timestamp)
        .map(|date| date.format("%d/%m/%Y %H:%M:%S").to_string())
        .unwrap_or_else(|_| timestamp.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        CpuSummary, GpuAdapter, GpuSummary, HostInfo, ProcessSample, RamSummary, ResourceKind,
    };
    use crate::verdict::build_verdict;

    fn sample_process(
        pid: u32,
        name: &str,
        cpu_percent: f32,
        ram_bytes: u64,
        ram_percent: f32,
        gpu_percent: f32,
        gpu_memory_bytes: u64,
    ) -> ProcessSample {
        ProcessSample {
            pid,
            name: name.to_string(),
            cpu_percent,
            ram_bytes,
            ram_percent,
            gpu_percent,
            gpu_memory_bytes,
        }
    }

    fn sample_snapshot(gpu_available: bool) -> Snapshot {
        let cpu = CpuSummary {
            usage_percent: 37.5,
            logical_cpus: 8,
            per_core_percent: vec![37.5; 8],
        };
        let ram = RamSummary {
            used_bytes: 9_395_000_000,
            total_bytes: 16_000_000_000,
            usage_percent: 58.7,
            swap_used_bytes: 100_000_000,
            swap_total_bytes: 4_000_000_000,
        };
        let adapters = vec![GpuAdapter {
            name: "GPU de prueba".to_string(),
            dedicated_memory_bytes: 2 * 1024 * 1024 * 1024,
            shared_memory_bytes: 8 * 1024 * 1024 * 1024,
        }];
        let gpu = GpuSummary {
            available: gpu_available,
            usage_percent: gpu_available.then_some(64.0),
            dedicated_memory_used_bytes: gpu_available.then_some(512 * 1024 * 1024),
            shared_memory_used_bytes: gpu_available.then_some(128 * 1024 * 1024),
            dedicated_memory_total_bytes: gpu_available.then_some(2 * 1024 * 1024 * 1024),
            adapters: if gpu_available {
                adapters.clone()
            } else {
                Vec::new()
            },
            note: (!gpu_available).then(|| "sin contadores de GPU".to_string()),
        };
        let top_cpu = vec![sample_process(101, "compilador.exe", 25.0, 0, 0.0, 0.0, 0)];
        let top_ram = vec![sample_process(
            202,
            "navegador.exe",
            3.0,
            2 * 1024 * 1024 * 1024,
            12.5,
            0.0,
            0,
        )];
        let top_gpu = if gpu_available {
            vec![sample_process(
                303,
                "juego.exe",
                10.0,
                0,
                0.0,
                55.0,
                400 * 1024 * 1024,
            )]
        } else {
            Vec::new()
        };
        let verdict = build_verdict(&cpu, &ram, &gpu, &top_cpu, &top_ram, &top_gpu);

        Snapshot {
            timestamp: "2026-12-22T16:05:12+01:00".to_string(),
            host: HostInfo {
                hostname: "equipo-de-prueba".to_string(),
                os: "Windows 11 Pro".to_string(),
                kernel: "10.0".to_string(),
                cpu_model: "CPU de prueba".to_string(),
                logical_cpus: 8,
                total_ram_bytes: 16_000_000_000,
                adapters: adapters.clone(),
            },
            cpu,
            ram,
            gpu,
            top_cpu,
            top_ram,
            top_gpu,
            total_processes: 150,
            verdict,
        }
    }

    #[test]
    fn texto_sin_color_contiene_todas_las_secciones() {
        let snapshot = sample_snapshot(true);
        let palette = Palette::new(ColorMode::Never, true);
        let text = render_text(&snapshot, &palette, false);

        assert!(!text.contains('\x1b'), "no debe haber códigos ANSI");
        assert!(text.contains("MONITOR DE RECURSOS · equipo-de-prueba"));
        assert!(text.contains("22/12/2026 16:05:12"));
        assert!(text.contains("RESUMEN"));
        assert!(text.contains("TOP CPU · 1 de 150 procesos"));
        assert!(text.contains("TOP RAM · 1 de 150 procesos"));
        assert!(text.contains("TOP GPU · 1 de 150 procesos"));
        assert!(text.contains("compilador.exe"));
        assert!(text.contains("navegador.exe"));
        assert!(text.contains("juego.exe"));
        assert!(text.contains("CONCLUSIÓN"));
        assert!(text.contains(&snapshot.verdict.headline));
        // La GPU (64 %) es el recurso dominante; CPU y RAM aparecen como viñetas.
        assert_eq!(snapshot.verdict.dominant_resource, ResourceKind::Gpu);
        assert!(text.contains("· CPU (37.5 %): quien más CPU está usando es compilador.exe"));
        assert!(text.contains("· RAM (58.7 %): quien más RAM está usando es navegador.exe"));
    }

    #[test]
    fn texto_con_color_incluye_codigos_ansi_y_limpia_pantalla() {
        let snapshot = sample_snapshot(true);
        let palette = Palette::new(ColorMode::Always, false);
        let text = render_text(&snapshot, &palette, true);

        assert!(text.starts_with("\x1b[2J\x1b[3J\x1b[H"));
        assert!(text.contains("\x1b[1;36m"));
        assert!(text.contains("\x1b[32m"));
    }

    #[test]
    fn gpu_no_disponible_se_muestra_en_el_informe() {
        let snapshot = sample_snapshot(false);
        let palette = Palette::new(ColorMode::Never, false);
        let text = render_text(&snapshot, &palette, false);

        assert!(text.contains("GPU  no disponible · sin contadores de GPU"));
        assert!(text.contains("TOP GPU · 0 de 150 procesos"));
        assert!(text.contains("GPU no disponible: sin contadores de GPU"));
        assert!(text.contains("· GPU: no disponible en este sistema (sin contadores de GPU)."));
    }

    #[test]
    fn vram_usada_mayor_que_la_informada_por_dxgi_se_muestra_solo_en_uso() {
        let mut snapshot = sample_snapshot(true);
        snapshot.gpu.dedicated_memory_used_bytes = Some(1024 * 1024 * 1024);
        snapshot.gpu.dedicated_memory_total_bytes = Some(495 * 1024 * 1024);
        let palette = Palette::new(ColorMode::Never, false);
        let text = render_text(&snapshot, &palette, false);

        assert!(text.contains("VRAM dedicada en uso: 1.00 GB"));
        assert!(!text.contains("VRAM dedicada: "));
        assert!(text.contains("memoria compartida: 128.0 MB"));
    }

    #[test]
    fn la_barra_es_proporcional_y_se_limita() {
        let palette = Palette::new(ColorMode::Never, false);
        assert_eq!(
            palette.bar(50.0, 20),
            format!("{}{}", "█".repeat(10), "░".repeat(10))
        );
        assert_eq!(palette.bar(0.0, 20), "░".repeat(20));
        assert_eq!(palette.bar(100.0, 20), "█".repeat(20));
        assert_eq!(palette.bar(250.0, 20), "█".repeat(20));
        assert_eq!(palette.bar(-10.0, 20), "░".repeat(20));
    }

    #[test]
    fn los_nombres_largos_se_recortan_con_elipsis() {
        assert_eq!(fit_name("corto", 12), "corto");
        assert_eq!(fit_name("doce_caracte", 12), "doce_caracte");
        let fitted = fit_name("un_nombre_extremadamente_largo_para_la_tabla", 12);
        assert_eq!(fitted.chars().count(), 12);
        assert!(fitted.ends_with('…'));
    }

    #[test]
    fn el_ancho_de_nombres_se_adapta_y_se_limita() {
        let mut snapshot = sample_snapshot(true);
        snapshot.top_cpu[0].name = "a".to_string();
        snapshot.top_ram[0].name = "b".to_string();
        snapshot.top_gpu[0].name = "c".to_string();
        assert_eq!(process_name_width(&snapshot), MIN_NAME_WIDTH);

        snapshot.top_cpu[0].name = "x".repeat(100);
        assert_eq!(process_name_width(&snapshot), MAX_NAME_WIDTH);
        let fitted = fit_name(&snapshot.top_cpu[0].name, process_name_width(&snapshot));
        assert_eq!(fitted.chars().count(), MAX_NAME_WIDTH);
        assert!(fitted.ends_with('…'));
    }

    #[test]
    fn minuscula_inicial_y_fecha() {
        assert_eq!(lowercase_first("Quien más CPU usa"), "quien más CPU usa");
        assert_eq!(lowercase_first(""), "");
        assert_eq!(
            pretty_timestamp("2026-12-22T16:05:12+01:00"),
            "22/12/2026 16:05:12"
        );
        assert_eq!(pretty_timestamp("texto raro"), "texto raro");
    }

    #[test]
    fn json_con_todos_los_campos_clave() {
        let snapshot = sample_snapshot(true);
        let json = render_json(&snapshot, true).expect("debe serializar");
        let value: serde_json::Value = serde_json::from_str(&json).expect("debe ser JSON válido");

        assert_eq!(value["verdict"]["dominant_resource"], "gpu");
        assert_eq!(value["verdict"]["findings"][0]["resource"], "cpu");
        assert_eq!(value["top_cpu"][0]["name"], "compilador.exe");
        assert_eq!(value["top_gpu"][0]["pid"], 303);
        assert_eq!(value["gpu"]["available"], true);
        assert!(value["timestamp"].is_string());

        let compact = render_json(&snapshot, false).expect("debe serializar");
        assert!(!compact.contains('\n'));
    }
}
