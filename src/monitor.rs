//! Toma de muestras del sistema (CPU, RAM y GPU) y construcción de la instantánea.

use std::time::Duration;

use chrono::{DateTime, Local, SecondsFormat};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, ProcessesToUpdate, RefreshKind, System};

use crate::gpu::{GpuProbe, GpuSample};
use crate::model::{
    CpuSummary, GpuAdapter, GpuSummary, HostInfo, ProcessSample, RamSummary, Snapshot,
};
use crate::util::{clamp_percent, round1, round2};
use crate::verdict::build_verdict;

/// Toma una instantánea completa del sistema.
///
/// La función duerme `interval` entre la primera y la segunda lectura para que
/// sysinfo y los contadores PDH puedan calcular porcentajes.
pub fn collect_snapshot(interval: Duration, top_n: usize) -> Snapshot {
    let now = Local::now();

    // Sonda de GPU: primera lectura antes de esperar.
    let mut gpu_probe = GpuProbe::new();
    gpu_probe.prime();

    // CPU y memoria: `new_with_specifics` ya hace la primera lectura de CPU.
    let mut sys = System::new_with_specifics(
        RefreshKind::new()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything()),
    );
    // Primera lectura de procesos: sirve de línea base para calcular su CPU.
    sys.refresh_processes(ProcessesToUpdate::All, true);

    std::thread::sleep(interval);

    // Segunda lectura: con la diferencia de tiempo se obtienen los porcentajes.
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let gpu_sample = gpu_probe.sample();
    build_snapshot(now, &sys, &gpu_sample, gpu_probe.adapters(), top_n)
}

/// Convierte el estado de `sysinfo` y de la sonda de GPU en una `Snapshot`.
fn build_snapshot(
    now: DateTime<Local>,
    sys: &System,
    gpu: &GpuSample,
    adapters: &[GpuAdapter],
    top_n: usize,
) -> Snapshot {
    let logical_cpus = sys.cpus().len().max(1);

    let cpu = CpuSummary {
        usage_percent: round1(clamp_percent(sys.global_cpu_usage())),
        logical_cpus,
        per_core_percent: sys
            .cpus()
            .iter()
            .map(|core| round1(clamp_percent(core.cpu_usage())))
            .collect(),
    };

    let total_ram = sys.total_memory();
    let used_ram = sys.used_memory().min(total_ram);
    let ram_percent = percentage(used_ram, total_ram);
    let ram = RamSummary {
        used_bytes: used_ram,
        total_bytes: total_ram,
        usage_percent: round1(ram_percent),
        swap_used_bytes: sys.used_swap(),
        swap_total_bytes: sys.total_swap(),
    };

    let total_processes = sys.processes().len();
    let mut processes: Vec<ProcessSample> = Vec::with_capacity(total_processes);
    for (pid, process) in sys.processes() {
        let pid = pid.as_u32();
        let (gpu_percent, gpu_memory_bytes) = gpu
            .per_process
            .get(&pid)
            .map(|usage| (usage.utilization_percent, usage.memory_bytes))
            .unwrap_or((0.0, 0));
        let ram_bytes = process.memory();

        processes.push(ProcessSample {
            pid,
            name: process.name().to_string_lossy().into_owned(),
            // sysinfo devuelve la CPU del proceso respecto a un solo núcleo;
            // se divide entre los núcleos lógicos para obtener % del total.
            cpu_percent: round1(clamp_percent(process.cpu_usage() / logical_cpus as f32)),
            ram_bytes,
            ram_percent: round2(percentage(ram_bytes, total_ram)),
            gpu_percent: round1(clamp_percent(gpu_percent)),
            gpu_memory_bytes,
        });
    }

    let top_cpu = top_processes(
        &processes,
        top_n,
        |process| process.cpu_percent > 0.0,
        |a, b| {
            b.cpu_percent
                .total_cmp(&a.cpu_percent)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.pid.cmp(&b.pid))
        },
    );

    let top_ram = top_processes(
        &processes,
        top_n,
        |process| process.ram_bytes > 0,
        |a, b| {
            b.ram_bytes
                .cmp(&a.ram_bytes)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.pid.cmp(&b.pid))
        },
    );

    let top_gpu = top_processes(
        &processes,
        top_n,
        |process| gpu.available && (process.gpu_percent > 0.0 || process.gpu_memory_bytes > 0),
        |a, b| {
            b.gpu_percent
                .total_cmp(&a.gpu_percent)
                .then_with(|| b.gpu_memory_bytes.cmp(&a.gpu_memory_bytes))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.pid.cmp(&b.pid))
        },
    );

    let dedicated_total: u64 = adapters
        .iter()
        .map(|adapter| adapter.dedicated_memory_bytes)
        .sum();
    let gpu_summary = GpuSummary {
        available: gpu.available && gpu.usage_percent.is_some(),
        usage_percent: gpu.usage_percent,
        dedicated_memory_used_bytes: gpu.dedicated_memory_used_bytes,
        shared_memory_used_bytes: gpu.shared_memory_used_bytes,
        dedicated_memory_total_bytes: (dedicated_total > 0).then_some(dedicated_total),
        adapters: adapters.to_vec(),
        note: gpu.note.clone(),
    };

    let cpu_model = sys
        .cpus()
        .first()
        .map(|core| core.brand().trim().to_string())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "CPU desconocida".to_string());

    let host = HostInfo {
        hostname: System::host_name().unwrap_or_else(|| "equipo-desconocido".to_string()),
        os: System::long_os_version()
            .or_else(System::name)
            .unwrap_or_else(|| "sistema desconocido".to_string()),
        kernel: System::kernel_version().unwrap_or_default(),
        cpu_model,
        logical_cpus,
        total_ram_bytes: total_ram,
        adapters: adapters.to_vec(),
    };

    let verdict = build_verdict(&cpu, &ram, &gpu_summary, &top_cpu, &top_ram, &top_gpu);

    Snapshot {
        timestamp: now.to_rfc3339_opts(SecondsFormat::Secs, false),
        host,
        cpu,
        ram,
        gpu: gpu_summary,
        top_cpu,
        top_ram,
        top_gpu,
        total_processes,
        verdict,
    }
}

/// Porcentaje `part / total` limitado a `0.0..=100.0` (0 si el total es 0).
fn percentage(part: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    clamp_percent((part as f64 / total as f64 * 100.0) as f32)
}

/// Filtra, ordena (según `compare`) y recorta la lista de procesos.
fn top_processes<F, C>(
    processes: &[ProcessSample],
    top_n: usize,
    include: F,
    compare: C,
) -> Vec<ProcessSample>
where
    F: Fn(&ProcessSample) -> bool,
    C: Fn(&ProcessSample, &ProcessSample) -> std::cmp::Ordering,
{
    let mut selected: Vec<ProcessSample> = processes
        .iter()
        .filter(|process| include(process))
        .cloned()
        .collect();
    selected.sort_by(compare);
    selected.truncate(top_n);
    selected
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::ColorMode;
    use crate::report::{render_text, Palette};

    #[test]
    fn la_instantanea_es_coherente_y_serializable() {
        let snapshot = collect_snapshot(Duration::from_millis(250), 5);

        assert!((0.0..=100.0).contains(&snapshot.cpu.usage_percent));
        assert_eq!(
            snapshot.cpu.per_core_percent.len(),
            snapshot.cpu.logical_cpus
        );
        assert!(snapshot.ram.total_bytes > 0);
        assert!(snapshot.ram.used_bytes <= snapshot.ram.total_bytes);
        assert!((0.0..=100.0).contains(&snapshot.ram.usage_percent));
        assert!(!snapshot.host.hostname.is_empty());
        assert!(!snapshot.host.cpu_model.is_empty());
        assert!(snapshot.top_cpu.len() <= 5);
        assert!(snapshot.top_ram.len() <= 5);
        assert!(snapshot.top_gpu.len() <= 5);
        assert_eq!(snapshot.verdict.findings.len(), 3);
        assert!(!snapshot.verdict.headline.is_empty());
        assert!(!snapshot.verdict.explanation.is_empty());
        assert!(snapshot.total_processes > 0);

        let json = serde_json::to_string(&snapshot).expect("la instantánea debe serializarse");
        let value: serde_json::Value =
            serde_json::from_str(&json).expect("el JSON debe ser válido");
        assert!(value["verdict"]["dominant_resource"].is_string());
        assert!(value["cpu"]["usage_percent"].is_number());
        assert!(value["top_ram"].is_array());

        let palette = Palette::new(ColorMode::Never, false);
        let text = render_text(&snapshot, &palette, false);
        assert!(text.contains("CONCLUSIÓN"));
        assert!(text.contains("RESUMEN"));
    }
}
