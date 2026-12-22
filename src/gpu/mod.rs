//! Lectura del uso de la GPU.
//!
//! En Windows se usan los contadores de rendimiento PDH (`GPU Engine` y
//! `GPU Process Memory`) y DXGI para identificar los adaptadores. En el resto
//! de sistemas operativos se devuelve una muestra «no disponible».

use std::collections::HashMap;

#[cfg(any(windows, test))]
pub(crate) mod parse;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::GpuProbe;

#[cfg(not(windows))]
mod unsupported;
#[cfg(not(windows))]
pub use unsupported::GpuProbe;

/// Uso de la GPU por parte de un proceso.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProcessGpu {
    /// Porcentaje de utilización (0-100): el motor que más usa el proceso.
    pub utilization_percent: f32,
    /// Memoria de GPU del proceso (dedicada + compartida), en bytes.
    pub memory_bytes: u64,
}

/// Resultado de una medición de la GPU.
#[derive(Debug, Clone, Default)]
pub struct GpuSample {
    /// `true` si se pudo medir la utilización de la GPU.
    pub available: bool,
    /// Porcentaje de uso de la GPU (0-100): el motor más ocupado.
    pub usage_percent: Option<f32>,
    /// Suma de la memoria dedicada usada por todos los procesos.
    pub dedicated_memory_used_bytes: Option<u64>,
    /// Suma de la memoria compartida usada por todos los procesos.
    pub shared_memory_used_bytes: Option<u64>,
    /// Uso por PID.
    pub per_process: HashMap<u32, ProcessGpu>,
    /// Motivo cuando la GPU no está disponible o los datos son parciales.
    pub note: Option<String>,
}

impl GpuSample {
    /// Crea una muestra que indica que la GPU no está disponible.
    pub fn unavailable(note: impl Into<String>) -> Self {
        Self {
            available: false,
            note: Some(note.into()),
            ..Self::default()
        }
    }
}
