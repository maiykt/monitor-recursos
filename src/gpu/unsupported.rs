//! Implementación vacía de la sonda de GPU para sistemas que no son Windows.

use crate::gpu::GpuSample;
use crate::model::GpuAdapter;

/// Sonda que siempre informa de que la GPU no está disponible.
#[derive(Debug, Default)]
pub struct GpuProbe;

impl GpuProbe {
    pub fn new() -> Self {
        Self
    }

    pub fn prime(&mut self) -> bool {
        false
    }

    pub fn sample(&mut self) -> GpuSample {
        GpuSample::unavailable("el análisis de GPU solo está disponible en Windows por ahora")
    }

    pub fn adapters(&self) -> &[GpuAdapter] {
        &[]
    }
}
