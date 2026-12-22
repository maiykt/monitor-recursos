//! Implementación de la lectura de GPU para Windows.
//!
//! * **Utilización**: contador PDH `\GPU Engine(*)\Utilization Percentage`.
//!   Cada instancia corresponde a un motor (3D, copia, decodificación de vídeo,
//!   etc.) de un proceso. La utilización de un proceso es la de su motor más
//!   ocupado y la del sistema es la del motor más ocupado sumando todos los
//!   procesos (el mismo criterio que usa el Administrador de tareas).
//! * **Memoria**: contadores `\GPU Process Memory(*)\Dedicated Usage` y
//!   `\GPU Process Memory(*)\Shared Usage`.
//! * **Adaptadores**: DXGI (`CreateDXGIFactory1` / `EnumAdapters1`) para
//!   obtener el nombre y la memoria de cada adaptador.

use std::collections::HashMap;
use std::mem::size_of;

use windows::core::PCWSTR;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA,
};

use crate::gpu::parse::{parse_engine_key, parse_pid};
use crate::gpu::{GpuSample, ProcessGpu};
use crate::model::GpuAdapter;
use crate::util::round1;

const PATH_ENGINE_UTIL: &str = r"\GPU Engine(*)\Utilization Percentage";
const PATH_PROCESS_DEDICATED: &str = r"\GPU Process Memory(*)\Dedicated Usage";
const PATH_PROCESS_SHARED: &str = r"\GPU Process Memory(*)\Shared Usage";

/// `PDH_FMT_NOCAP100`: permite valores superiores a 100 en lugar de recortarlos.
const PDH_FMT_NOCAP100: u32 = 0x0000_8000;

/// Códigos de estado válidos de un contador formateado.
const PDH_CSTATUS_VALID_DATA: u32 = 0;
const PDH_CSTATUS_NEW_DATA: u32 = 1;

/// Bandera DXGI de adaptador por software (por ejemplo, el renderizador básico).
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

/// Consulta PDH abierta y contadores asociados.
pub struct GpuProbe {
    query: PDH_HQUERY,
    engine_util: Option<PDH_HCOUNTER>,
    process_dedicated: Option<PDH_HCOUNTER>,
    process_shared: Option<PDH_HCOUNTER>,
    adapters: Vec<GpuAdapter>,
    primed: bool,
    error: Option<String>,
}

impl GpuProbe {
    /// Abre la consulta PDH y registra los contadores de GPU.
    ///
    /// Nunca falla de forma fatal: si algo no está disponible, `sample()`
    /// devolverá una muestra con `available = false` y una nota explicativa.
    pub fn new() -> Self {
        let adapters = load_adapters();
        let mut probe = Self {
            query: PDH_HQUERY::default(),
            engine_util: None,
            process_dedicated: None,
            process_shared: None,
            adapters,
            primed: false,
            error: None,
        };

        let mut query = PDH_HQUERY::default();
        // SAFETY: `query` es una variable local válida y se cierra en `Drop`.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if status != 0 {
            probe.error = Some(format!(
                "no se pudo abrir la consulta de contadores de GPU (código 0x{status:08X})"
            ));
            return probe;
        }

        probe.query = query;
        probe.engine_util = add_counter(query, PATH_ENGINE_UTIL);
        probe.process_dedicated = add_counter(query, PATH_PROCESS_DEDICATED);
        probe.process_shared = add_counter(query, PATH_PROCESS_SHARED);

        if probe.engine_util.is_none() {
            probe.error = Some(
                "los contadores de rendimiento de la GPU no están disponibles en este sistema"
                    .to_string(),
            );
        }
        probe
    }

    /// Toma la primera muestra de los contadores (antes del periodo de espera).
    ///
    /// Devuelve `true` si la consulta quedó lista para leer una segunda muestra.
    pub fn prime(&mut self) -> bool {
        if self.error.is_some() || self.query.is_invalid() {
            return false;
        }
        // SAFETY: la consulta está abierta y es válida.
        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != 0 {
            self.error = Some(format!(
                "no se pudo tomar la primera muestra de GPU (código 0x{status:08X})"
            ));
            return false;
        }
        self.primed = true;
        true
    }

    /// Toma la segunda muestra y construye el resultado.
    pub fn sample(&mut self) -> GpuSample {
        if let Some(error) = &self.error {
            return GpuSample::unavailable(error.clone());
        }
        if !self.primed {
            return GpuSample::unavailable("no se tomó la primera muestra de GPU");
        }

        // SAFETY: la consulta está abierta y es válida.
        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != 0 {
            return GpuSample::unavailable(format!(
                "no se pudo tomar la segunda muestra de GPU (código 0x{status:08X})"
            ));
        }

        let mut sample = GpuSample::default();

        if let Some(counter) = self.engine_util {
            match read_counter_array(counter) {
                Ok(items) => {
                    let mut per_process: HashMap<u32, f32> = HashMap::new();
                    let mut per_engine: HashMap<String, f32> = HashMap::new();

                    for (instance, value) in items {
                        let (Some(pid), Some(engine_key)) =
                            (parse_pid(&instance), parse_engine_key(&instance))
                        else {
                            continue;
                        };
                        let value = if value.is_finite() {
                            value.max(0.0) as f32
                        } else {
                            0.0
                        };

                        let process_entry = per_process.entry(pid).or_insert(0.0);
                        if value > *process_entry {
                            *process_entry = value;
                        }
                        *per_engine.entry(engine_key).or_insert(0.0) += value;
                    }

                    let overall = per_engine
                        .values()
                        .copied()
                        .fold(0.0_f32, f32::max)
                        .clamp(0.0, 100.0);
                    sample.usage_percent = Some(round1(overall));
                    sample.per_process = per_process
                        .into_iter()
                        .map(|(pid, utilization)| {
                            (
                                pid,
                                ProcessGpu {
                                    utilization_percent: round1(utilization.clamp(0.0, 100.0)),
                                    memory_bytes: 0,
                                },
                            )
                        })
                        .collect();
                }
                Err(code) => {
                    sample.note = Some(format!(
                        "no se pudo leer la utilización de la GPU (código 0x{code:08X})"
                    ));
                }
            }
        }

        if let Some(items) = self
            .process_dedicated
            .and_then(|counter| read_counter_array(counter).ok())
        {
            let mut total: u64 = 0;
            for (instance, value) in items {
                let Some(pid) = parse_pid(&instance) else {
                    continue;
                };
                let bytes = bytes_from_double(value);
                total = total.saturating_add(bytes);
                let entry = sample.per_process.entry(pid).or_default();
                entry.memory_bytes = entry.memory_bytes.saturating_add(bytes);
            }
            sample.dedicated_memory_used_bytes = Some(total);
        }

        if let Some(items) = self
            .process_shared
            .and_then(|counter| read_counter_array(counter).ok())
        {
            let mut total: u64 = 0;
            for (instance, value) in items {
                let Some(pid) = parse_pid(&instance) else {
                    continue;
                };
                let bytes = bytes_from_double(value);
                total = total.saturating_add(bytes);
                let entry = sample.per_process.entry(pid).or_default();
                entry.memory_bytes = entry.memory_bytes.saturating_add(bytes);
            }
            sample.shared_memory_used_bytes = Some(total);
        }

        sample.available = sample.usage_percent.is_some();
        if !sample.available && sample.note.is_none() {
            sample.note = Some("no hay datos de utilización de la GPU".to_string());
        }
        sample
    }

    /// Adaptadores de vídeo detectados al crear la sonda.
    pub fn adapters(&self) -> &[GpuAdapter] {
        &self.adapters
    }
}

impl Default for GpuProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for GpuProbe {
    fn drop(&mut self) {
        if !self.query.is_invalid() {
            // SAFETY: la consulta fue abierta por `PdhOpenQueryW` y no se vuelve a usar.
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}

/// Registra un contador en inglés (independiente del idioma de Windows).
fn add_counter(query: PDH_HQUERY, path: &str) -> Option<PDH_HCOUNTER> {
    let wide_path = wide(path);
    let mut counter = PDH_HCOUNTER::default();
    // SAFETY: `query` está abierta, `wide_path` termina en nulo y `counter` es válido.
    let status =
        unsafe { PdhAddEnglishCounterW(query, PCWSTR(wide_path.as_ptr()), 0, &mut counter) };
    if status == 0 {
        Some(counter)
    } else {
        None
    }
}

/// Lee un contador con comodín y devuelve pares `(instancia, valor)`.
fn read_counter_array(counter: PDH_HCOUNTER) -> Result<Vec<(String, f64)>, u32> {
    let format = PDH_FMT(PDH_FMT_DOUBLE.0 | PDH_FMT_NOCAP100);
    let mut buffer_size: u32 = 0;
    let mut item_count: u32 = 0;

    // Primera llamada: solo se consulta el tamaño necesario del búfer.
    // SAFETY: los punteros apuntan a variables locales válidas.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, format, &mut buffer_size, &mut item_count, None)
    };
    if status != PDH_MORE_DATA && status != 0 {
        return Err(status);
    }
    if item_count == 0 || buffer_size == 0 {
        return Ok(Vec::new());
    }

    let item_size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    let capacity = (buffer_size as usize)
        .div_ceil(item_size)
        .max(item_count as usize);
    let mut buffer = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); capacity];

    // Segunda llamada: se rellena el búfer con los elementos.
    // SAFETY: el búfer tiene al menos `buffer_size` bytes y está correctamente alineado.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter,
            format,
            &mut buffer_size,
            &mut item_count,
            Some(buffer.as_mut_ptr()),
        )
    };
    if status != 0 {
        return Err(status);
    }

    let mut result = Vec::with_capacity(item_count as usize);
    for item in buffer.iter().take(item_count as usize) {
        let valid = item.FmtValue.CStatus == PDH_CSTATUS_VALID_DATA
            || item.FmtValue.CStatus == PDH_CSTATUS_NEW_DATA;
        if !valid {
            continue;
        }
        // SAFETY: `szName` es una cadena UTF-16 terminada en nulo gestionada por PDH
        // y el valor se interpreta como `double` porque se pidió `PDH_FMT_DOUBLE`.
        let name = unsafe { item.szName.to_string() };
        let Ok(name) = name else {
            continue;
        };
        let value = unsafe { item.FmtValue.Anonymous.doubleValue };
        result.push((name, value));
    }
    Ok(result)
}

fn bytes_from_double(value: f64) -> u64 {
    if value.is_finite() && value > 0.0 {
        value.round() as u64
    } else {
        0
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enumera los adaptadores de vídeo hardware mediante DXGI.
fn load_adapters() -> Vec<GpuAdapter> {
    let mut adapters = Vec::new();
    // SAFETY: todas las llamadas COM/DXGI se hacen con interfaces válidas.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return adapters;
        };
        let mut index: u32 = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE != 0 {
                continue;
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end]);
            adapters.push(GpuAdapter {
                name,
                dedicated_memory_bytes: desc.DedicatedVideoMemory as u64,
                shared_memory_bytes: desc.SharedSystemMemory as u64,
            });
        }
    }
    adapters
}
