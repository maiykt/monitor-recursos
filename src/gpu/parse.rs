//! Interpretación de los nombres de instancia de los contadores PDH de GPU.
//!
//! Ejemplos de nombres de instancia:
//!
//! * `pid_1234_luid_0x00000000_0x0000F657_phys_0_eng_0_engtype_3D`
//! * `pid_1234_luid_0x00000000_0x0000F657_phys_0`

/// Extrae el PID de un nombre de instancia como
/// `pid_1234_luid_0x00000000_0x0000F657_phys_0_eng_0_engtype_3D`.
pub fn parse_pid(instance: &str) -> Option<u32> {
    let lower = instance.to_ascii_lowercase();
    let rest = lower.strip_prefix("pid_")?;
    let digits = rest.split('_').next()?;
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// Extrae la clave del motor GPU de un nombre de instancia: todo lo que sigue
/// al PID (adaptador, motor y tipo de motor), sin el PID.
///
/// La clave permite sumar la utilización de varios procesos sobre el mismo
/// motor y mantener separados los motores de distintos adaptadores.
pub fn parse_engine_key(instance: &str) -> Option<String> {
    let lower = instance.to_ascii_lowercase();
    let rest = lower.strip_prefix("pid_")?;
    let (_, engine) = rest.split_once('_')?;
    if engine.contains("_engtype_") {
        Some(engine.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_el_pid() {
        assert_eq!(
            parse_pid("pid_1234_luid_0x00000000_0x0000F657_phys_0_eng_0_engtype_3D"),
            Some(1234)
        );
        assert_eq!(
            parse_pid("pid_4_luid_0x00000000_0x0000f657_phys_0_eng_8_engtype_copy"),
            Some(4)
        );
        assert_eq!(
            parse_pid("pid_987654_luid_0x00000000_0x00010583_phys_0"),
            Some(987654)
        );
    }

    #[test]
    fn rechaza_nombres_invalidos() {
        assert_eq!(parse_pid(""), None);
        assert_eq!(parse_pid("pid_"), None);
        assert_eq!(parse_pid("pid_abc_luid_0"), None);
        assert_eq!(parse_pid("otro_1234_luid_0"), None);
        assert_eq!(parse_pid("pid_-5_luid_0"), None);
    }

    #[test]
    fn extrae_la_clave_del_motor() {
        assert_eq!(
            parse_engine_key("pid_1234_luid_0x00000000_0x0000F657_phys_0_eng_0_engtype_3D")
                .as_deref(),
            Some("luid_0x00000000_0x0000f657_phys_0_eng_0_engtype_3d")
        );
        // La clave no depende del PID: dos procesos sobre el mismo motor coinciden.
        let a = parse_engine_key("pid_10_luid_0x0_0x1_phys_0_eng_0_engtype_3D");
        let b = parse_engine_key("pid_20_luid_0x0_0x1_phys_0_eng_0_engtype_3D");
        assert_eq!(a, b);
        // El nombre de la memoria de proceso no es un motor.
        assert_eq!(
            parse_engine_key("pid_1234_luid_0x00000000_0x0000F657_phys_0"),
            None
        );
    }
}
