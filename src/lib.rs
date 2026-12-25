use std::collections::{BTreeMap, HashMap};

pub const CORE_USAGE_LABEL: &str = "Core Usage (i3 6100)";
pub const MEMORY_LOAD_LABEL: &str = "Physical Memory Load";
pub const P106_CORE_LOAD_LABEL: &str = "GPU Core Load (P106-100)";
pub const P106_TEMPERATURE_LABEL: &str = "GPU Temperature (P106-100)";
pub const P106_POWER_LABEL: &str = "GPU Power (P106-100)";
pub const P106_FAN_RPM_LABEL: &str = "GPU Fan";
pub const P106_FAN_PERCENT_LABEL: &str = "GPU Fan (P106)";
pub const HD6670_D3D_USAGE_LABEL: &str = "GPU D3D Usage (HD6670)";
pub const HD6670_TEMPERATURE_LABEL: &str = "GPU Thermal Diode (HD6670)";
pub const INTEL_HD530_D3D_USAGE_LABEL: &str = "GPU D3D Usage (HD 530)";
pub const INTEL_HD530_D3D_MEMORY_LABEL: &str = "GPU D3D Memory Dynamic (HD 530)";
pub const DISK_ONE_TEMPERATURE_PREFIX: &str = "Drive Temperature (WD1602ABYS-";
pub const DISK_ONE_ACTIVITY_LABEL: &str = "Total Activity (WD1602ABYS)";
pub const DISK_TWO_TEMPERATURE_LABEL: &str = "Drive Airflow Temperature (HGST HTS545050A7E680)";
pub const DISK_TWO_ACTIVITY_LABEL: &str = "Total Activity (HGST HTS545050A7E680)";

pub fn value_for_label_prefix(values: &HashMap<String, f64>, prefix: &str) -> Option<f64> {
    values
        .iter()
        .find_map(|(label, value)| label.starts_with(prefix).then_some(*value))
}

pub fn disk_activity_from_idle(idle_time: f64) -> Option<f64> {
    idle_time
        .is_finite()
        .then(|| (100.0 - idle_time).clamp(0.0, 100.0))
}

pub fn sample_positions(viewbox_width: f32, sample_count: usize) -> Vec<f32> {
    let first_slot = 60usize.saturating_sub(sample_count);
    (0..sample_count)
        .map(|index| (first_slot + index) as f32 * viewbox_width / 59.0)
        .collect()
}

pub fn format_decimal(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

pub fn format_compact_decimal(value: f64, decimals: usize) -> String {
    let formatted = format_decimal(value, decimals);
    formatted
        .strip_suffix(",0")
        .unwrap_or(&formatted)
        .to_owned()
}

pub fn format_grouped_integer(value: f64) -> String {
    let rounded = format!("{value:.0}");
    let (sign, digits) = rounded
        .strip_prefix('-')
        .map_or(("", rounded.as_str()), |digits| ("-", digits));
    let mut grouped = String::with_capacity(rounded.len() + rounded.len() / 3);
    for (index, digit) in digits.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    let grouped: String = grouped.chars().rev().collect();
    format!("{sign}{grouped}")
}

#[derive(Default)]
struct SensorValues {
    label: Option<String>,
    raw: Option<String>,
}

pub fn parse_vsb_values(
    entries: impl IntoIterator<Item = (String, String)>,
) -> HashMap<String, f64> {
    let mut sensors = BTreeMap::<usize, SensorValues>::new();

    for (name, value) in entries {
        let (prefix, index) = if let Some(index) = name.strip_prefix("Label") {
            ("label", index)
        } else if let Some(index) = name.strip_prefix("ValueRaw") {
            ("raw", index)
        } else {
            continue;
        };

        let Ok(index) = index.parse::<usize>() else {
            continue;
        };
        let sensor = sensors.entry(index).or_default();
        match prefix {
            "label" => sensor.label = Some(value),
            "raw" => sensor.raw = Some(value),
            _ => unreachable!(),
        }
    }

    let mut values = HashMap::new();
    for (_, sensor) in sensors {
        let (Some(label), Some(raw)) = (sensor.label, sensor.raw) else {
            continue;
        };
        let Ok(value) = raw.parse::<f64>() else {
            continue;
        };
        if value.is_finite() {
            values.insert(label, value);
        }
    }
    values
}

#[cfg(windows)]
pub mod registry {
    use super::parse_vsb_values;
    use std::collections::HashMap;
    use winreg::{
        enums::{HKEY_CURRENT_USER, REG_SZ},
        RegKey,
    };

    pub fn read_vsb_values() -> std::io::Result<HashMap<String, f64>> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let vsb = hkcu.open_subkey("Software\\HWiNFO64\\VSB")?;
        let mut entries = Vec::new();

        for item in vsb.enum_values() {
            let (name, value) = item?;
            if value.vtype != REG_SZ {
                continue;
            }
            if name.starts_with("Label") || name.starts_with("ValueRaw") {
                let text: String = vsb.get_value(&name)?;
                entries.push((name, text));
            }
        }

        Ok(parse_vsb_values(entries))
    }
}

#[cfg(windows)]
pub mod disk_activity;

#[cfg(test)]
mod tests {
    use super::{
        disk_activity_from_idle, format_compact_decimal, format_decimal, format_grouped_integer,
        parse_vsb_values, sample_positions, value_for_label_prefix, CORE_USAGE_LABEL,
        MEMORY_LOAD_LABEL,
    };
    use std::collections::HashMap;

    #[test]
    fn formats_decimal_values_with_a_comma_and_groups_integer_units() {
        assert_eq!(format_decimal(33.9, 1), "33,9");
        assert_eq!(format_compact_decimal(45.0, 1), "45");
        assert_eq!(format_compact_decimal(45.5, 1), "45,5");
        assert_eq!(format_grouped_integer(12_691.0), "12.691");
        assert_eq!(format_grouped_integer(1_028.0), "1.028");
        assert_eq!(format_grouped_integer(352.0), "352");
    }

    #[test]
    fn sample_positions_fill_the_chart_and_pin_recent_samples_to_the_right() {
        let full = sample_positions(118.0, 60);
        assert_eq!(full.first(), Some(&0.0));
        assert_eq!(full.last(), Some(&118.0));

        assert_eq!(sample_positions(118.0, 2), vec![116.0, 118.0]);
        assert_eq!(sample_positions(118.0, 1), vec![118.0]);
    }

    #[test]
    fn pairs_raw_values_with_their_exact_labels() {
        let entries = [
            ("ValueRaw7", "41"),
            ("Label1", CORE_USAGE_LABEL),
            ("Value1", "999"),
            ("ValueRaw1", "27.9"),
            ("Label2", MEMORY_LOAD_LABEL),
            ("ValueRaw2", "70.0"),
            ("Label7", "Drive Temperature"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let values = parse_vsb_values(entries);

        assert_eq!(values.get(CORE_USAGE_LABEL), Some(&27.9));
        assert_eq!(values.get(MEMORY_LOAD_LABEL), Some(&70.0));
        assert_eq!(values.get("Drive Temperature"), Some(&41.0));
        assert!(!values.contains_key("Value1"));
    }

    #[test]
    fn skips_incomplete_invalid_and_non_finite_values() {
        let entries = [
            ("Label0", "incomplete"),
            ("Label1", "bad decimal"),
            ("ValueRaw1", "12,5"),
            ("Label2", "not finite"),
            ("ValueRaw2", "NaN"),
            ("Label3", "valid"),
            ("ValueRaw3", "12.5"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let values = parse_vsb_values(entries);

        assert_eq!(values.len(), 1);
        assert_eq!(values.get("valid"), Some(&12.5));
    }

    #[test]
    fn label_matching_is_case_sensitive_and_ignores_other_value_fields() {
        let entries = [
            ("Label0", "core usage (i3 6100)"),
            ("ValueRaw0", "50"),
            ("Label1", CORE_USAGE_LABEL),
            ("Value1", "80"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let values = parse_vsb_values(entries);

        assert!(!values.contains_key(CORE_USAGE_LABEL));
        assert_eq!(values.get("core usage (i3 6100)"), Some(&50.0));
    }

    #[test]
    fn disk_activity_converts_idle_time_and_clamps_to_percentage_range() {
        assert_eq!(disk_activity_from_idle(91.0), Some(9.0));
        assert_eq!(disk_activity_from_idle(-5.0), Some(100.0));
        assert_eq!(disk_activity_from_idle(120.0), Some(0.0));
        assert_eq!(disk_activity_from_idle(f64::NAN), None);
    }

    #[test]
    fn disk_temperature_prefix_lookup_does_not_require_a_serial_suffix() {
        let values = HashMap::from([(
            "Drive Temperature (WD1602ABYS-varying-suffix)".to_owned(),
            41.0,
        )]);

        assert_eq!(
            value_for_label_prefix(&values, "Drive Temperature (WD1602ABYS-"),
            Some(41.0)
        );
    }
}
