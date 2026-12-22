//! Estructuras de datos que describen una instantánea del sistema.
//!
//! Todas las estructuras derivan `Serialize` para poder emitir la salida en JSON.

use serde::Serialize;

/// Recurso del sistema que se analiza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceKind {
    Cpu,
    Ram,
    Gpu,
}

impl ResourceKind {
    /// Nombre corto del recurso: `CPU`, `RAM` o `GPU`.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Gpu => "GPU",
        }
    }

    /// Posición del recurso dentro del vector `Verdict::findings`.
    pub fn index(self) -> usize {
        match self {
            Self::Cpu => 0,
            Self::Ram => 1,
            Self::Gpu => 2,
        }
    }
}

/// Adaptador de vídeo detectado en el sistema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GpuAdapter {
    pub name: String,
    pub dedicated_memory_bytes: u64,
    pub shared_memory_bytes: u64,
}

/// Información general del equipo.
#[derive(Debug, Clone, Serialize)]
pub struct HostInfo {
    pub hostname: String,
    pub os: String,
    pub kernel: String,
    pub cpu_model: String,
    pub logical_cpus: usize,
    pub total_ram_bytes: u64,
    pub adapters: Vec<GpuAdapter>,
}

/// Uso global de la CPU.
#[derive(Debug, Clone, Serialize)]
pub struct CpuSummary {
    /// Porcentaje de uso de toda la CPU (0-100).
    pub usage_percent: f32,
    pub logical_cpus: usize,
    /// Porcentaje de uso de cada núcleo lógico (0-100).
    pub per_core_percent: Vec<f32>,
}

/// Uso global de la memoria RAM y de la memoria de intercambio.
#[derive(Debug, Clone, Serialize)]
pub struct RamSummary {
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub usage_percent: f32,
    pub swap_used_bytes: u64,
    pub swap_total_bytes: u64,
}

/// Uso global de la GPU.
#[derive(Debug, Clone, Serialize)]
pub struct GpuSummary {
    /// `true` si se pudieron leer datos de utilización de la GPU.
    pub available: bool,
    /// Porcentaje de uso de la GPU (0-100); es el motor más ocupado.
    pub usage_percent: Option<f32>,
    pub dedicated_memory_used_bytes: Option<u64>,
    pub shared_memory_used_bytes: Option<u64>,
    pub dedicated_memory_total_bytes: Option<u64>,
    pub adapters: Vec<GpuAdapter>,
    /// Explicación cuando la GPU no está disponible o los datos son parciales.
    pub note: Option<String>,
}

/// Consumo de un proceso en todos los recursos.
#[derive(Debug, Clone, Serialize)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    /// Porcentaje de la CPU total (0-100).
    pub cpu_percent: f32,
    pub ram_bytes: u64,
    /// Porcentaje de la RAM total (0-100).
    pub ram_percent: f32,
    /// Porcentaje de la GPU (0-100).
    pub gpu_percent: f32,
    /// Memoria de GPU usada por el proceso (dedicada + compartida).
    pub gpu_memory_bytes: u64,
}

/// Referencia al proceso que lidera el consumo de un recurso.
#[derive(Debug, Clone, Serialize)]
pub struct ProcessRef {
    pub pid: u32,
    pub name: String,
    /// Valor que lo convierte en el mayor consumidor: % de CPU/GPU o bytes de RAM.
    pub value: f64,
    /// Porcentaje del recurso total que representa ese valor (0-100).
    pub share_percent: Option<f32>,
    /// Representación legible del valor, por ejemplo `2.05 GB` o `21.3 %`.
    pub display_value: String,
}

/// Conclusión para un recurso concreto.
#[derive(Debug, Clone, Serialize)]
pub struct ResourceFinding {
    pub resource: ResourceKind,
    /// Uso global del recurso; `None` si no está disponible (GPU en otros SO).
    pub usage_percent: Option<f32>,
    pub top_process: Option<ProcessRef>,
    /// Frase que explica quién está usando el recurso.
    pub message: String,
}

/// Veredicto final: qué recurso soporta la mayor carga y quién lo está usando.
#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    /// Recurso con el porcentaje de uso más alto.
    pub dominant_resource: ResourceKind,
    pub dominant_usage_percent: f32,
    /// `true` si ningún recurso llega al umbral de carga baja.
    pub low_load: bool,
    /// Titular corto, por ejemplo `La mayor carga está en la RAM: 61.2 % de uso.`
    pub headline: String,
    /// Explicación de quién está usando el recurso dominante.
    pub explanation: String,
    /// Una conclusión por recurso, en el orden CPU, RAM y GPU.
    pub findings: Vec<ResourceFinding>,
}

/// Instantánea completa del sistema en un momento dado.
#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// Marca de tiempo en formato RFC 3339.
    pub timestamp: String,
    pub host: HostInfo,
    pub cpu: CpuSummary,
    pub ram: RamSummary,
    pub gpu: GpuSummary,
    pub top_cpu: Vec<ProcessSample>,
    pub top_ram: Vec<ProcessSample>,
    pub top_gpu: Vec<ProcessSample>,
    pub total_processes: usize,
    pub verdict: Verdict,
}
