//! Cálculo del veredicto: qué recurso soporta la mayor carga y qué proceso
//! es el principal responsable de cada uno.

use crate::model::{
    CpuSummary, GpuSummary, ProcessRef, ProcessSample, RamSummary, ResourceFinding, ResourceKind,
    Verdict,
};
use crate::util::{clamp_percent, format_bytes, round1, round2};

/// Por debajo de este porcentaje de uso del recurso dominante se considera que
/// el sistema está poco cargado.
pub const LOW_LOAD_THRESHOLD: f32 = 25.0;

/// Construye el veredicto a partir de los totales y de las listas de procesos
/// ordenadas de mayor a menor consumo (solo se usa el primer elemento de cada una).
pub fn build_verdict(
    cpu: &CpuSummary,
    ram: &RamSummary,
    gpu: &GpuSummary,
    top_cpu: &[ProcessSample],
    top_ram: &[ProcessSample],
    top_gpu: &[ProcessSample],
) -> Verdict {
    let cpu_usage = clamp_percent(cpu.usage_percent);
    let ram_usage = clamp_percent(ram.usage_percent);
    let gpu_usage = gpu.usage_percent.map(clamp_percent);

    let findings = vec![
        cpu_finding(cpu_usage, top_cpu.first()),
        ram_finding(ram_usage, top_ram.first()),
        gpu_finding(gpu, gpu_usage, top_gpu.first()),
    ];

    // El recurso dominante es el que tiene el porcentaje de uso más alto.
    // En caso de empate gana el orden CPU > RAM > GPU.
    let mut dominant = ResourceKind::Cpu;
    let mut dominant_usage = cpu_usage;
    if ram_usage > dominant_usage {
        dominant = ResourceKind::Ram;
        dominant_usage = ram_usage;
    }
    if let Some(usage) = gpu_usage {
        if usage > dominant_usage {
            dominant = ResourceKind::Gpu;
            dominant_usage = usage;
        }
    }

    let low_load = dominant_usage < LOW_LOAD_THRESHOLD;
    let label = dominant.label();
    let headline = if low_load {
        format!(
            "El sistema está tranquilo: la mayor carga es la {label} ({dominant_usage:.1} %), por debajo del {LOW_LOAD_THRESHOLD:.0} %."
        )
    } else {
        format!("La mayor carga está en la {label}: {dominant_usage:.1} % de uso.")
    };
    let explanation = findings[dominant.index()].message.clone();

    Verdict {
        dominant_resource: dominant,
        dominant_usage_percent: round1(dominant_usage),
        low_load,
        headline,
        explanation,
        findings,
    }
}

fn cpu_finding(usage: f32, top: Option<&ProcessSample>) -> ResourceFinding {
    match top {
        Some(process) if process.cpu_percent > 0.0 => {
            let cpu = round1(process.cpu_percent);
            ResourceFinding {
                resource: ResourceKind::Cpu,
                usage_percent: Some(round1(usage)),
                top_process: Some(ProcessRef {
                    pid: process.pid,
                    name: process.name.clone(),
                    value: f64::from(cpu),
                    share_percent: Some(cpu),
                    display_value: format!("{cpu:.1} %"),
                }),
                message: format!(
                    "Quien más CPU está usando es {} (PID {}) con un {cpu:.1} % del total.",
                    process.name, process.pid
                ),
            }
        }
        _ => ResourceFinding {
            resource: ResourceKind::Cpu,
            usage_percent: Some(round1(usage)),
            top_process: None,
            message: "Ningún proceso está consumiendo CPU de forma apreciable.".to_string(),
        },
    }
}

fn ram_finding(usage: f32, top: Option<&ProcessSample>) -> ResourceFinding {
    match top {
        Some(process) if process.ram_bytes > 0 => {
            let size = format_bytes(process.ram_bytes);
            let share = round2(process.ram_percent);
            ResourceFinding {
                resource: ResourceKind::Ram,
                usage_percent: Some(round1(usage)),
                top_process: Some(ProcessRef {
                    pid: process.pid,
                    name: process.name.clone(),
                    value: process.ram_bytes as f64,
                    share_percent: Some(share),
                    display_value: size.clone(),
                }),
                message: format!(
                    "Quien más RAM está usando es {} (PID {}) con {size} ({share:.1} % de la RAM total).",
                    process.name, process.pid
                ),
            }
        }
        _ => ResourceFinding {
            resource: ResourceKind::Ram,
            usage_percent: Some(round1(usage)),
            top_process: None,
            message: "No hay procesos con memoria residente apreciable.".to_string(),
        },
    }
}

fn gpu_finding(gpu: &GpuSummary, usage: Option<f32>, top: Option<&ProcessSample>) -> ResourceFinding {
    if !gpu.available {
        let note = gpu
            .note
            .clone()
            .unwrap_or_else(|| "no hay datos de GPU disponibles".to_string());
        return ResourceFinding {
            resource: ResourceKind::Gpu,
            usage_percent: None,
            top_process: None,
            message: format!("No disponible en este sistema ({note})."),
        };
    }

    let usage_value = usage.unwrap_or(0.0);
    match top {
        Some(process) if process.gpu_percent > 0.0 => {
            let gpu_percent = round1(process.gpu_percent);
            ResourceFinding {
                resource: ResourceKind::Gpu,
                usage_percent: Some(round1(usage_value)),
                top_process: Some(ProcessRef {
                    pid: process.pid,
                    name: process.name.clone(),
                    value: f64::from(gpu_percent),
                    share_percent: Some(gpu_percent),
                    display_value: format!("{gpu_percent:.1} %"),
                }),
                message: format!(
                    "Quien más está usando la GPU es {} (PID {}) con un {gpu_percent:.1} % de la GPU.",
                    process.name, process.pid
                ),
            }
        }
        Some(process) if process.gpu_memory_bytes > 0 => {
            let size = format_bytes(process.gpu_memory_bytes);
            ResourceFinding {
                resource: ResourceKind::Gpu,
                usage_percent: Some(round1(usage_value)),
                top_process: Some(ProcessRef {
                    pid: process.pid,
                    name: process.name.clone(),
                    value: process.gpu_memory_bytes as f64,
                    share_percent: None,
                    display_value: size.clone(),
                }),
                message: format!(
                    "Ningún proceso usa la GPU de forma apreciable; quien más memoria de GPU ocupa es {} (PID {}) con {size}.",
                    process.name, process.pid
                ),
            }
        }
        _ => ResourceFinding {
            resource: ResourceKind::Gpu,
            usage_percent: Some(round1(usage_value)),
            top_process: None,
            message: "Ningún proceso está usando la GPU ahora mismo.".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::GpuAdapter;

    fn cpu(usage: f32) -> CpuSummary {
        CpuSummary {
            usage_percent: usage,
            logical_cpus: 8,
            per_core_percent: vec![usage; 8],
        }
    }

    fn ram(usage: f32) -> RamSummary {
        RamSummary {
            used_bytes: 8 * 1024 * 1024 * 1024,
            total_bytes: 16 * 1024 * 1024 * 1024,
            usage_percent: usage,
            swap_used_bytes: 0,
            swap_total_bytes: 0,
        }
    }

    fn gpu(usage: f32) -> GpuSummary {
        GpuSummary {
            available: true,
            usage_percent: Some(usage),
            dedicated_memory_used_bytes: Some(512 * 1024 * 1024),
            shared_memory_used_bytes: Some(128 * 1024 * 1024),
            dedicated_memory_total_bytes: Some(2 * 1024 * 1024 * 1024),
            adapters: vec![GpuAdapter {
                name: "GPU de prueba".to_string(),
                dedicated_memory_bytes: 2 * 1024 * 1024 * 1024,
                shared_memory_bytes: 8 * 1024 * 1024 * 1024,
            }],
            note: None,
        }
    }

    fn gpu_unavailable() -> GpuSummary {
        GpuSummary {
            available: false,
            usage_percent: None,
            dedicated_memory_used_bytes: None,
            shared_memory_used_bytes: None,
            dedicated_memory_total_bytes: None,
            adapters: Vec::new(),
            note: Some("sin contadores".to_string()),
        }
    }

    fn process(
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

    #[test]
    fn cpu_domina_cuando_tiene_el_uso_mas_alto() {
        let top_cpu = [process(101, "videojuego.exe", 62.5, 0, 0.0, 0.0, 0)];
        let verdict = build_verdict(
            &cpu(80.0),
            &ram(40.0),
            &gpu(10.0),
            &top_cpu,
            &[],
            &[],
        );

        assert_eq!(verdict.dominant_resource, ResourceKind::Cpu);
        assert_eq!(verdict.dominant_usage_percent, 80.0);
        assert!(!verdict.low_load);
        assert!(verdict.headline.contains("CPU"));
        assert!(verdict.headline.contains("80.0 %"));
        assert!(verdict.explanation.contains("videojuego.exe"));
        assert!(verdict.explanation.contains("62.5 %"));

        let top = verdict.findings[0].top_process.as_ref().expect("hay proceso");
        assert_eq!(top.pid, 101);
        assert_eq!(top.share_percent, Some(62.5));
        assert_eq!(top.display_value, "62.5 %");
    }

    #[test]
    fn ram_domina_cuando_tiene_el_uso_mas_alto() {
        let four_gib = 4 * 1024 * 1024 * 1024;
        let top_ram = [process(202, "chrome.exe", 3.0, four_gib, 25.0, 0.0, 0)];
        let verdict = build_verdict(
            &cpu(10.0),
            &ram(70.0),
            &gpu(5.0),
            &[],
            &top_ram,
            &[],
        );

        assert_eq!(verdict.dominant_resource, ResourceKind::Ram);
        assert!(!verdict.low_load);
        assert!(verdict.headline.contains("RAM"));
        assert!(verdict.explanation.contains("chrome.exe"));
        assert!(verdict.explanation.contains("4.00 GB"));
        assert!(verdict.explanation.contains("25.0 % de la RAM total"));
        let top = verdict.findings[1].top_process.as_ref().expect("hay proceso");
        assert_eq!(top.value, four_gib as f64);
        assert_eq!(top.share_percent, Some(25.0));
    }

    #[test]
    fn gpu_domina_cuando_tiene_el_uso_mas_alto() {
        let top_gpu = [process(303, "juego.exe", 12.0, 0, 0.0, 85.0, 0)];
        let verdict = build_verdict(
            &cpu(20.0),
            &ram(50.0),
            &gpu(90.0),
            &[],
            &[],
            &top_gpu,
        );

        assert_eq!(verdict.dominant_resource, ResourceKind::Gpu);
        assert!(!verdict.low_load);
        assert!(verdict.headline.contains("GPU"));
        assert!(verdict.headline.contains("90.0 %"));
        assert!(verdict.explanation.contains("juego.exe"));
        assert!(verdict.explanation.contains("85.0 % de la GPU"));
    }

    #[test]
    fn carga_baja_cuando_ningun_recurso_llega_al_umbral() {
        let verdict = build_verdict(&cpu(5.0), &ram(20.0), &gpu(1.0), &[], &[], &[]);

        assert!(verdict.low_load);
        assert_eq!(verdict.dominant_resource, ResourceKind::Ram);
        assert!(verdict.headline.contains("tranquilo"));
        assert!(verdict.headline.contains("25 %"));
        assert_eq!(
            verdict.explanation,
            "No hay procesos con memoria residente apreciable."
        );
    }

    #[test]
    fn gpu_no_disponible_no_puede_ser_dominante() {
        let verdict = build_verdict(&cpu(10.0), &ram(20.0), &gpu_unavailable(), &[], &[], &[]);

        assert_eq!(verdict.dominant_resource, ResourceKind::Ram);
        let gpu_finding = &verdict.findings[2];
        assert_eq!(gpu_finding.usage_percent, None);
        assert!(gpu_finding.top_process.is_none());
        assert_eq!(
            gpu_finding.message,
            "No disponible en este sistema (sin contadores)."
        );
    }

    #[test]
    fn gpu_sin_uso_pero_con_memoria_lo_indica() {
        let top_gpu = [process(404, "navegador.exe", 0.0, 0, 0.0, 0.0, 300 * 1024 * 1024)];
        let verdict = build_verdict(&cpu(10.0), &ram(40.0), &gpu(0.0), &[], &[], &top_gpu);

        assert_eq!(verdict.dominant_resource, ResourceKind::Ram);
        let gpu_finding = &verdict.findings[2];
        assert_eq!(gpu_finding.usage_percent, Some(0.0));
        assert!(gpu_finding.message.contains("memoria de GPU"));
        assert!(gpu_finding.message.contains("navegador.exe"));
        assert!(gpu_finding.message.contains("300.0 MB"));
        let top = gpu_finding.top_process.as_ref().expect("hay proceso");
        assert_eq!(top.share_percent, None);
        assert_eq!(top.display_value, "300.0 MB");
    }

    #[test]
    fn sin_procesos_lo_indicar_en_cada_recurso() {
        let verdict = build_verdict(&cpu(0.0), &ram(0.0), &gpu(0.0), &[], &[], &[]);

        assert_eq!(verdict.dominant_resource, ResourceKind::Cpu);
        assert!(verdict.low_load);
        assert_eq!(
            verdict.explanation,
            "Ningún proceso está consumiendo CPU de forma apreciable."
        );
        assert!(verdict.findings[0].top_process.is_none());
        assert!(verdict.findings[1].top_process.is_none());
        assert!(verdict.findings[2].top_process.is_none());
    }

    #[test]
    fn empate_favorece_el_orden_cpu_ram_gpu() {
        let verdict = build_verdict(&cpu(50.0), &ram(50.0), &gpu(50.0), &[], &[], &[]);
        assert_eq!(verdict.dominant_resource, ResourceKind::Cpu);
    }

    #[test]
    fn los_porcentajes_fuera_de_rango_se_limitan() {
        let verdict = build_verdict(&cpu(250.0), &ram(-10.0), &gpu(30.0), &[], &[], &[]);
        assert_eq!(verdict.dominant_resource, ResourceKind::Cpu);
        assert_eq!(verdict.dominant_usage_percent, 100.0);
        assert_eq!(verdict.findings[1].usage_percent, Some(0.0));
    }
}
