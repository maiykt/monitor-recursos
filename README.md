# monitor-recursos

[![CI](https://github.com/maiykt/monitor-recursos/actions/workflows/ci.yml/badge.svg)](https://github.com/maiykt/monitor-recursos/actions/workflows/ci.yml)

Herramienta de línea de comandos escrita en **Rust** que analiza el consumo de
**CPU, RAM y GPU** del equipo y responde a una pregunta concreta: **¿en qué se
está usando la mayor parte de los recursos y qué proceso es el responsable?**

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![Plataforma](https://img.shields.io/badge/plataforma-Windows%20%7C%20Linux%20%7C%20macOS-blue)
![Licencia](https://img.shields.io/badge/licencia-MIT-green)

## Características

- Resumen del uso global de **CPU**, **RAM** (y swap) y **GPU** con barras de progreso.
- Lista de los **procesos que más consumen** cada recurso (`--top N`).
- **Veredicto**: indica qué recurso soporta la mayor carga y qué proceso (PID y
  valor) está usando la mayor parte de ese recurso; también da una conclusión
  para cada uno de los otros dos recursos.
- Modo **`--watch`** para actualizar la información continuamente.
- Salida **JSON** (`--json`) para integrarla en scripts o paneles.
- En Windows, el uso de GPU se obtiene de los **contadores de rendimiento PDH**
  (`GPU Engine` y `GPU Process Memory`) y los adaptadores se identifican con
  **DXGI**. No requiere controladores propietarios ni herramientas externas.
- Si la GPU no está disponible (por ejemplo, en Linux o en una máquina virtual
  sin contadores de GPU), el programa lo indica y sigue funcionando con CPU y RAM.

## Requisitos

- Rust estable (1.82 o superior). Se instala con [rustup](https://rustup.rs/).
- Windows 10/11 para el análisis de GPU. En Linux y macOS el programa compila y
  funciona, pero la GPU aparece como «no disponible».
- En Windows, el enlazador de MSVC (incluido con las *Build Tools* de Visual
  Studio o con Visual Studio Community).

## Compilación y uso

```bash
git clone https://github.com/maiykt/monitor-recursos.git
cd monitor-recursos
cargo build --release
```

El ejecutable queda en `target/release/monitor-recursos.exe` (Windows) o
`target/release/monitor-recursos` (Linux/macOS). También se puede ejecutar
directamente con `cargo run --release --`:

```bash
cargo run --release
cargo run --release -- --top 10 --interval 500
```

### Opciones

| Opción | Descripción | Valor por defecto |
| --- | --- | --- |
| `-n`, `--top <N>` | Número de procesos que se muestran por recurso (1-50) | `5` |
| `-i`, `--interval <MS>` | Periodo de muestreo en milisegundos (200-60000) | `1000` |
| `-w`, `--watch` | Actualiza la pantalla continuamente (Ctrl+C para salir) | desactivado |
| `--json` | Emite la instantánea en JSON (con `--watch`, una línea JSON por muestra) | desactivado |
| `--color <MODO>` | `auto`, `always` o `never` (también se acepta `siempre`/`nunca`) | `auto` |
| `-h`, `--help` | Muestra la ayuda | |
| `-V`, `--version` | Muestra la versión | |

Las opciones con valor admiten tanto `--top 5` como `--top=5`.

### Ejemplos

```bash
# Análisis único con los valores por defecto
monitor-recursos

# Ver los 10 procesos que más consumen, con un muestreo de medio segundo
monitor-recursos --top 10 --interval 500

# Monitorización continua
monitor-recursos --watch --top 3 --interval 1000

# Exportar la instantánea a JSON y extraer el veredicto con PowerShell
monitor-recursos --json --top 3 > informe.json
(Get-Content informe.json -Raw | ConvertFrom-Json).verdict.headline

# Lo mismo con jq (Linux/macOS)
monitor-recursos --json | jq '.verdict.headline, .verdict.explanation'
```

## Salida de ejemplo

Salida real del ejecutable en un runner `windows-latest` de GitHub Actions
(Windows Server 2025, 4 hilos, sin GPU física; el renderizador por software de
Windows expone los contadores de GPU):

```text
  MONITOR DE RECURSOS · runnervm8z2it
  Windows Server 2025 Datacenter · 22/12/2026 21:01:19

  RESUMEN
  CPU  █░░░░░░░░░░░░░░░░░░░   4.2 %   AMD EPYC 9V74 80-Core Processor · 4 hilos
  RAM  ███░░░░░░░░░░░░░░░░░  16.9 %   2.70 GB / 15.99 GB · swap 0 B / 2.88 GB
  GPU  █░░░░░░░░░░░░░░░░░░░   5.9 %   Microsoft Basic Render Driver
                                      VRAM dedicada en uso: 0 B · memoria compartida: 16.0 KB

  TOP CPU · 3 de 145 procesos
   1. WindowsTerminal.exe  PID 3440      1.6 %  ░░░░░░░░░░░░░░░░░░
   2. Runner.Listener.exe  PID 10096     0.4 %  ░░░░░░░░░░░░░░░░░░
   3. Runner.Worker.exe  PID 8896      0.4 %  ░░░░░░░░░░░░░░░░░░
  TOP RAM · 5 de 145 procesos
   1. explorer.exe  PID 8056      160.5 MB    1.0 %  ░░░░░░░░░░░░░░░░░░
   2. StartMenuExperienceHost.e…  PID 8708      129.6 MB    0.8 %  ░░░░░░░░░░░░░░░░░░
   3. SearchHost.exe  PID 8748      109.1 MB    0.7 %  ░░░░░░░░░░░░░░░░░░
   4. Runner.Worker.exe  PID 8896       95.1 MB    0.6 %  ░░░░░░░░░░░░░░░░░░
   5. MsMpEng.exe  PID 3900       90.0 MB    0.6 %  ░░░░░░░░░░░░░░░░░░
  TOP GPU · 4 de 145 procesos · uso y memoria de GPU
   1. WindowsTerminal.exe  PID 3440      5.9 %  █░░░░░░░░░░░░░░░░░  mem. GPU: 0 B
   2. dwm.exe  PID 6124      3.0 %  █░░░░░░░░░░░░░░░░░  mem. GPU: 0 B
   3. System  PID 4         0.0 %  ░░░░░░░░░░░░░░░░░░  mem. GPU: 8.0 KB
   4. csrss.exe  PID 6168      0.0 %  ░░░░░░░░░░░░░░░░░░  mem. GPU: 8.0 KB

  CONCLUSIÓN
  ▶ El sistema está tranquilo: la mayor carga es la RAM (16.9 %), por debajo del 25 %.
    Quien más RAM está usando es explorer.exe (PID 8056) con 160.5 MB (1.0 % de la RAM total).
    · CPU (4.2 %): quien más CPU está usando es WindowsTerminal.exe (PID 3440) con un 1.6 % del total.
    · GPU (5.9 %): quien más está usando la GPU es WindowsTerminal.exe (PID 3440) con un 5.9 % de la GPU.
```

En una terminal con colores (o con `--color always`) las barras, títulos y el
titular van coloreados en verde, amarillo o rojo según la carga. En el ejemplo
la lista `TOP CPU` muestra 3 procesos porque solo 3 tenían consumo de CPU
apreciable en ese instante; el resto de secciones muestran hasta `--top`.

## Cómo se interpretan los datos

### CPU

- El porcentaje global y el de cada proceso se expresan respecto a la
  **capacidad total** del equipo (0-100 %). `sysinfo` devuelve la CPU de un
  proceso respecto a un solo núcleo, por lo que se divide entre el número de
  núcleos lógicos.
- Se toman dos muestras separadas por `--interval`; el mínimo es de 200 ms
  porque `sysinfo` necesita ese margen para calcular diferencias fiables.

### RAM

- `usage_percent` es `usado / total`. La memoria de un proceso es su memoria
  residente (RSS) y su porcentaje se calcula sobre la RAM total.
- El swap (archivo de paginación en Windows) se muestra en el resumen cuando el
  sistema tiene uno configurado.

### GPU (Windows)

- **Utilización**: se lee el contador `\GPU Engine(*)\Utilization Percentage`.
  Cada instancia representa un motor de un proceso (`3D`, `Copy`,
  `Video Decode`, etc.). El uso de un proceso es el de **su motor más ocupado**;
  el uso global es el del **motor más ocupado** después de sumar la
  utilización de todos los procesos sobre el mismo motor. Es el mismo criterio
  que usa el Administrador de tareas de Windows.
- **Memoria de GPU**: se suman `\GPU Process Memory(*)\Dedicated Usage` y
  `\GPU Process Memory(*)\Shared Usage`. La memoria total dedicada mostrada en
  el resumen procede de DXGI (`DedicatedVideoMemory` del adaptador). En algunas
  GPU integradas los contadores PDH de memoria dedicada superan esa cifra; en
  ese caso el resumen muestra solo la cantidad en uso («VRAM dedicada en
  uso: …») para no dar un cociente incoherente.
- Los adaptadores que DXGI marca como *software* se excluyen de la lista. En
  algunas máquinas virtuales el adaptador básico («Microsoft Basic Render
  Driver») no lleva esa marca y aparece como adaptador detectado; sus
  contadores de GPU siguen funcionando con normalidad.
- En equipos con GPU integrada, la VRAM dedicada que reserva el sistema suele
  estar casi toda en uso; por eso se muestra también la memoria compartida.

### Veredicto

1. Se comparan los porcentajes globales de CPU, RAM y GPU (la GPU solo si está
   disponible). El **recurso dominante** es el de mayor porcentaje; en caso de
   empate gana el orden CPU > RAM > GPU.
2. Si el recurso dominante está por debajo del **25 %**, el veredicto indica que
   el sistema está tranquilo.
3. Para cada recurso se identifica el proceso líder:
   - CPU: mayor `cpu_percent`.
   - RAM: mayor memoria residente.
   - GPU: mayor `gpu_percent`; si ningún proceso usa la GPU de forma apreciable,
     se indica el proceso que más memoria de GPU ocupa.
4. El titular (`headline`) y la explicación (`explanation`) resumen el recurso
   dominante y su principal responsable. Las conclusiones de los otros dos
   recursos aparecen como viñetas debajo.

> Los valores son instantáneas del periodo de muestreo indicado; los procesos
> que arrancan o terminan durante la medición pueden aparecer con valores
> parciales.

## Salida JSON

Con `--json` se imprime un único objeto JSON con esta estructura (con
`--watch` se imprime un objeto compacto por línea):

```jsonc
{
  "timestamp": "2026-12-22T16:05:12+01:00",
  "host": {
    "hostname": "MI-PC",
    "os": "Windows 11 Pro",
    "kernel": "10.0.26100",
    "cpu_model": "AMD Ryzen 5 5500U with Radeon Graphics",
    "logical_cpus": 12,
    "total_ram_bytes": 16474873856,
    "adapters": [
      {
        "name": "AMD Radeon(TM) Graphics",
        "dedicated_memory_bytes": 536870912,
        "shared_memory_bytes": 8247939072
      }
    ]
  },
  "cpu": { "usage_percent": 12.3, "logical_cpus": 12, "per_core_percent": [12.3, "…"] },
  "ram": {
    "used_bytes": 9000000000,
    "total_bytes": 16474873856,
    "usage_percent": 54.6,
    "swap_used_bytes": 0,
    "swap_total_bytes": 0
  },
  "gpu": {
    "available": true,
    "usage_percent": 17.0,
    "dedicated_memory_used_bytes": 486113280,
    "shared_memory_used_bytes": 192421888,
    "dedicated_memory_total_bytes": 536870912,
    "adapters": [
      {
        "name": "AMD Radeon(TM) Graphics",
        "dedicated_memory_bytes": 536870912,
        "shared_memory_bytes": 8247939072
      }
    ],
    "note": null
  },
  "top_cpu": [
    {
      "pid": 1234,
      "name": "chrome.exe",
      "cpu_percent": 21.3,
      "ram_bytes": 2200000000,
      "ram_percent": 13.4,
      "gpu_percent": 9.3,
      "gpu_memory_bytes": 420000000
    }
  ],
  "top_ram": ["…"],
  "top_gpu": ["…"],
  "total_processes": 312,
  "verdict": {
    "dominant_resource": "ram",
    "dominant_usage_percent": 54.6,
    "low_load": false,
    "headline": "La mayor carga está en la RAM: 54.6 % de uso.",
    "explanation": "Quien más RAM está usando es chrome.exe (PID 1234) con 2.05 GB (13.4 % de la RAM total).",
    "findings": [
      {
        "resource": "cpu",
        "usage_percent": 12.3,
        "top_process": {
          "pid": 4567,
          "name": "node.exe",
          "value": 4.1,
          "share_percent": 4.1,
          "display_value": "4.1 %"
        },
        "message": "Quien más CPU está usando es node.exe (PID 4567) con un 4.1 % del total."
      },
      { "resource": "ram", "usage_percent": 54.6, "top_process": { "…": "…" }, "message": "…" },
      { "resource": "gpu", "usage_percent": 17.0, "top_process": { "…": "…" }, "message": "…" }
    ]
  }
}
```

`top_cpu`, `top_ram` y `top_gpu` son listas de objetos con la misma forma que
el proceso de ejemplo (`pid`, `name`, `cpu_percent`, `ram_bytes`,
`ram_percent`, `gpu_percent` y `gpu_memory_bytes`). Los `…` del bloque son
abreviaturas de este ejemplo, no aparecen en la salida real.

- `dominant_resource` y `findings[].resource` valen `"cpu"`, `"ram"` o `"gpu"`.
- `findings` siempre tiene tres elementos en el orden CPU, RAM y GPU. Si la GPU
  no está disponible, su `usage_percent` es `null` y `message` explica el motivo.
- `top_process.share_percent` es `null` cuando el líder de la GPU lo es solo por
  memoria de GPU.

## Estructura del proyecto

```text
monitor-recursos/
├── .github/workflows/ci.yml   # Integración continua (formato, clippy, pruebas y ejecución real)
├── Cargo.toml
├── LICENSE
├── README.md
└── src/
    ├── main.rs                # Punto de entrada, bucle de --watch y salida
    ├── cli.rs                 # Análisis de argumentos y ayuda
    ├── model.rs               # Estructuras de la instantánea (serializables a JSON)
    ├── monitor.rs             # Muestreo con sysinfo + sonda de GPU
    ├── verdict.rs             # Cálculo del recurso dominante y sus responsables
    ├── report.rs              # Informe de texto (colores, barras) y JSON
    ├── util.rs                # Redondeo, porcentajes y formato de bytes
    └── gpu/
        ├── mod.rs             # Tipos comunes de la sonda de GPU
        ├── parse.rs           # Interpretación de instancias PDH (PID y motor)
        ├── windows.rs         # PDH + DXGI (Windows)
        └── unsupported.rs     # Sustituto para otros sistemas operativos
```

## Pruebas e integración continua

```bash
cargo test            # pruebas unitarias y de integración (incluye una muestra real de 250 ms)
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
```

El flujo de trabajo de GitHub Actions (`.github/workflows/ci.yml`) comprueba el
formato, ejecuta Clippy y las pruebas en Windows y Linux, compila en modo
`release`, ejecuta el binario real en un runner de Windows (texto y JSON) y
publica el ejecutable como artefacto descargable.

## Limitaciones

- El uso de GPU solo se mide en Windows. En Linux/macOS se podría ampliar con
  NVML (NVIDIA) o `/sys/class/drm` (AMD/Intel), pero de momento no está implementado.
- El análisis de GPU depende de los contadores de rendimiento de Windows; en
  algunas máquinas virtuales o servidores sin WDDM pueden no existir y la GPU
  aparecerá como «no disponible».
- En sistemas con varias GPU, la utilización global es la del motor más ocupado
  entre todos los adaptadores y la memoria dedicada total es la suma de todos.
- Las unidades «GB/MB/KB» son binarias (1 GB = 1024³ bytes).

## Licencia

[MIT](LICENSE) © 2026 Maykel Starling Thomas Gonzalez
