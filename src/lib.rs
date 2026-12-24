use std::collections::{BTreeMap, HashMap};

pub const CORE_USAGE_LABEL: &str = "Core Usage (i3 6100)";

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

#[cfg(test)]
mod tests {
    use super::{parse_vsb_values, CORE_USAGE_LABEL};

    #[test]
    fn pairs_raw_values_with_their_exact_labels() {
        let entries = [
            ("ValueRaw7", "41"),
            ("Label1", CORE_USAGE_LABEL),
            ("Value1", "999"),
            ("ValueRaw1", "27.9"),
            ("Label7", "Drive Temperature"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let values = parse_vsb_values(entries);

        assert_eq!(values.get(CORE_USAGE_LABEL), Some(&27.9));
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
}
