use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::{fs, io};

pub const CORE_USAGE_LABEL: &str = "Core Usage (i3 6100)";
pub const MEMORY_LOAD_LABEL: &str = "Physical Memory Load";
pub const P106_CORE_LOAD_LABEL: &str = "GPU Core Load (P106-100)";
pub const P106_TEMPERATURE_LABEL: &str = "GPU Temperature (P106-100)";
pub const P106_POWER_LABEL: &str = "GPU Power (P106-100)";
pub const P106_FAN_RPM_LABEL: &str = "GPU Fan";
pub const P106_FAN_PERCENT_LABEL: &str = "GPU Fan (P106)";
pub const HD6670_FAN_PWM_LABEL: &str = "GPU Fan PWM (HD 6670)";
pub const HD6670_D3D_USAGE_LABEL: &str = "GPU D3D Usage (HD6670)";
pub const HD6670_TEMPERATURE_LABEL: &str = "GPU Thermal Diode (HD6670)";
pub const INTEL_HD530_D3D_USAGE_LABEL: &str = "GPU D3D Usage (HD 530)";
pub const INTEL_HD530_D3D_MEMORY_LABEL: &str = "GPU D3D Memory Dynamic (HD 530)";
pub const DISK_ACTIVITY_LABEL_PREFIX: &str = "Total Activity (";
pub const DISK_TEMPERATURE_LABEL_PREFIX: &str = "Drive Temperature (";
pub const DISK_AIRFLOW_TEMPERATURE_LABEL_PREFIX: &str = "Drive Airflow Temperature (";
pub const NVME_BUS_TYPE: i32 = 17;

#[derive(Clone, Debug, PartialEq)]
pub struct PhysicalDiskReading {
    pub name: String,
    pub temperature: Option<f64>,
    pub activity: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiskTypeDescriptor {
    pub model: String,
    pub bus_type: Option<i32>,
    pub incurs_seek_penalty: Option<bool>,
}

pub fn detect_physical_disks(values: &HashMap<String, f64>) -> Vec<PhysicalDiskReading> {
    let mut disks = values
        .iter()
        .filter_map(|(label, activity)| {
            let name = label
                .strip_prefix(DISK_ACTIVITY_LABEL_PREFIX)?
                .strip_suffix(')')?
                .trim();
            if name.is_empty() || !activity.is_finite() {
                return None;
            }

            Some(PhysicalDiskReading {
                name: name.to_owned(),
                temperature: find_disk_temperature(values, name),
                activity: activity.clamp(0.0, 100.0),
            })
        })
        .collect::<Vec<_>>();

    disks.sort_by(|left, right| {
        disk_sort_group(&left.name)
            .cmp(&disk_sort_group(&right.name))
            .then_with(|| normalize_model(&left.name).cmp(&normalize_model(&right.name)))
            .then_with(|| left.name.cmp(&right.name))
    });
    disks
}

fn find_disk_temperature(values: &HashMap<String, f64>, name: &str) -> Option<f64> {
    [
        DISK_TEMPERATURE_LABEL_PREFIX,
        DISK_AIRFLOW_TEMPERATURE_LABEL_PREFIX,
    ]
    .into_iter()
    .find_map(|prefix| {
        let mut matches = values
            .iter()
            .filter_map(|(label, value)| {
                let model = label.strip_prefix(prefix)?.strip_suffix(')')?;
                (value.is_finite() && model_text_matches(name, model)).then_some((label, value))
            })
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| left.0.cmp(right.0));
        matches.first().map(|(_, value)| **value)
    })
}

fn disk_sort_group(name: &str) -> u8 {
    let normalized = normalize_model(name);
    if normalized.starts_with("WD") {
        0
    } else if normalized.starts_with("HGST") {
        1
    } else {
        2
    }
}

fn normalize_model(model: &str) -> String {
    model
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

fn model_text_matches(name: &str, model: &str) -> bool {
    let name = normalize_model(name);
    let model = normalize_model(model);
    if name.is_empty() || model.is_empty() {
        return false;
    }
    if name == model {
        return true;
    }
    let is_model_suffix = |shorter: &str, longer: &str| {
        longer
            .strip_prefix(shorter)
            .is_some_and(|suffix| suffix.starts_with('-') || suffix.starts_with('_'))
    };
    is_model_suffix(&name, &model) || is_model_suffix(&model, &name)
}

pub fn disk_type_label(
    bus_type: Option<i32>,
    incurs_seek_penalty: Option<bool>,
) -> Option<&'static str> {
    match (bus_type, incurs_seek_penalty) {
        (Some(NVME_BUS_TYPE), Some(_)) => Some("NVMe"),
        (Some(_), Some(false)) => Some("SSD"),
        (Some(_), Some(true)) => Some("HDD"),
        _ => None,
    }
}

pub fn match_disk_type(name: &str, devices: &[DiskTypeDescriptor]) -> Option<&'static str> {
    let mut matching = devices
        .iter()
        .filter(|device| model_text_matches(name, &device.model));
    let device = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    disk_type_label(device.bus_type, device.incurs_seek_penalty)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct PowerConfig {
    pub hdd: f64,
    pub motherboard: f64,
    pub cpu_fan: f64,
    pub hd6670: f64,
    pub monitor: f64,
    pub psu_efficiency: f64,
}

impl Default for PowerConfig {
    fn default() -> Self {
        Self {
            hdd: 0.0,
            motherboard: 0.0,
            cpu_fan: 0.0,
            hd6670: 0.0,
            monitor: 0.0,
            psu_efficiency: 75.0,
        }
    }
}

impl PowerConfig {
    pub fn is_valid(&self) -> bool {
        [
            self.hdd,
            self.motherboard,
            self.cpu_fan,
            self.hd6670,
            self.monitor,
        ]
        .into_iter()
        .all(|value| value.is_finite() && value >= 0.0)
            && self.manual_inside().is_finite()
            && self.psu_efficiency.is_finite()
            && (50.0..=100.0).contains(&self.psu_efficiency)
    }

    pub fn manual_inside(&self) -> f64 {
        self.hdd + self.motherboard + self.cpu_fan + self.hd6670
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PowerBreakdown {
    pub measured: f64,
    pub manual: f64,
    pub inside: f64,
    pub psu_loss: f64,
    pub monitor: f64,
    pub total: f64,
}

pub fn calculate_power(
    cpu_package: Option<f64>,
    p106: Option<f64>,
    config: &PowerConfig,
) -> Option<PowerBreakdown> {
    if !config.is_valid() {
        return None;
    }
    let (Some(cpu), Some(gpu)) = (cpu_package, p106) else {
        return None;
    };
    if !cpu.is_finite() || cpu < 0.0 || !gpu.is_finite() || gpu < 0.0 {
        return None;
    }

    let measured = cpu + gpu;
    let manual = config.manual_inside();
    let inside = measured + manual;
    let psu_loss = inside / (config.psu_efficiency / 100.0) - inside;
    let total = inside + psu_loss + config.monitor;
    if !measured.is_finite() || !inside.is_finite() || !psu_loss.is_finite() || !total.is_finite() {
        return None;
    }
    Some(PowerBreakdown {
        measured,
        manual,
        inside,
        psu_loss,
        monitor: config.monitor,
        total,
    })
}

pub fn power_graph_maximum(highest_value: f64) -> f64 {
    if !highest_value.is_finite() || highest_value <= 250.0 {
        return 250.0;
    }
    (highest_value / 50.0).ceil() * 50.0
}

pub fn parse_power_value(value: &str) -> Result<f64, &'static str> {
    let normalized = value.trim().replace(',', ".");
    let parsed = normalized
        .parse::<f64>()
        .map_err(|_| "Nilai harus berupa angka")?;
    if parsed.is_finite() && parsed >= 0.0 {
        Ok(parsed)
    } else {
        Err("Nilai harus nol atau lebih")
    }
}

pub fn power_config_path() -> io::Result<PathBuf> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "variabel APPDATA tidak tersedia")
    })?;
    Ok(PathBuf::from(appdata).join("pantau").join("config.json"))
}

pub fn read_power_config(path: &Path) -> io::Result<PowerConfig> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(PowerConfig::default()),
        Err(error) => return Err(error),
    };
    let config = serde_json::from_str::<PowerConfig>(&contents).unwrap_or_default();
    Ok(if config.is_valid() {
        config
    } else {
        PowerConfig::default()
    })
}

pub fn write_power_config(path: &Path, config: &PowerConfig) -> io::Result<()> {
    if !config.is_valid() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "nilai pengaturan daya di luar rentang",
        ));
    }
    let Some(parent) = path.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "lokasi config tidak valid",
        ));
    };
    fs::create_dir_all(parent)?;
    let contents = serde_json::to_string_pretty(config)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    fs::write(path, contents)
}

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
    use std::io;
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };
    use winreg::{
        enums::{HKEY_CURRENT_USER, REG_SZ},
        RegKey,
    };

    const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const STARTUP_VALUE_NAME: &str = "pantau";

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

    pub fn hwinfo_is_running() -> io::Result<bool> {
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }

            let mut entry = PROCESSENTRY32W::default();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
            if !has_entry {
                let error = GetLastError();
                if error != ERROR_NO_MORE_FILES {
                    CloseHandle(snapshot);
                    return Err(io::Error::from_raw_os_error(error as i32));
                }
            }
            while has_entry {
                let name_length = entry
                    .szExeFile
                    .iter()
                    .position(|character| *character == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..name_length]);
                if name.eq_ignore_ascii_case("HWiNFO64.exe")
                    || name.eq_ignore_ascii_case("HWiNFO32.exe")
                {
                    found = true;
                    break;
                }
                has_entry = Process32NextW(snapshot, &mut entry) != 0;
                if !has_entry {
                    let error = GetLastError();
                    if error != ERROR_NO_MORE_FILES {
                        CloseHandle(snapshot);
                        return Err(io::Error::from_raw_os_error(error as i32));
                    }
                }
            }
            if CloseHandle(snapshot) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(found)
        }
    }

    pub fn startup_command() -> io::Result<Option<String>> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = match hkcu.open_subkey(RUN_KEY_PATH) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        match run_key.get_value(STARTUP_VALUE_NAME) {
            Ok(command) => Ok(Some(command)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn set_startup_command(command: Option<&str>) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        match command {
            Some(command) => {
                let (run_key, _) = hkcu.create_subkey(RUN_KEY_PATH)?;
                run_key.set_value(STARTUP_VALUE_NAME, &command)?;
            }
            None => {
                let run_key = match hkcu.open_subkey(RUN_KEY_PATH) {
                    Ok(key) => key,
                    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                    Err(error) => return Err(error),
                };
                match run_key.delete_value(STARTUP_VALUE_NAME) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    pub fn set_startup_enabled(enabled: bool) -> io::Result<()> {
        if enabled {
            let executable = std::env::current_exe()?;
            let command = format!("\"{}\"", executable.display());
            set_startup_command(Some(&command))
        } else {
            set_startup_command(None)
        }
    }

    pub fn refresh_startup_path() -> io::Result<()> {
        let Some(command) = startup_command()? else {
            return Ok(());
        };
        let executable = std::env::current_exe()?;
        let current_command = format!("\"{}\"", executable.display());
        if command != current_command {
            set_startup_command(Some(&current_command))?;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub mod disk_activity;
pub mod disk_types;

#[cfg(test)]
mod tests {
    use super::{
        calculate_power, detect_physical_disks, disk_activity_from_idle, disk_type_label,
        format_compact_decimal, format_decimal, format_grouped_integer, match_disk_type,
        parse_power_value, parse_vsb_values, power_graph_maximum, read_power_config,
        sample_positions, DiskTypeDescriptor, PowerConfig, CORE_USAGE_LABEL,
        DISK_ACTIVITY_LABEL_PREFIX, DISK_AIRFLOW_TEMPERATURE_LABEL_PREFIX,
        DISK_TEMPERATURE_LABEL_PREFIX, HD6670_FAN_PWM_LABEL, MEMORY_LOAD_LABEL, NVME_BUS_TYPE,
        P106_FAN_PERCENT_LABEL,
    };
    use std::collections::HashMap;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_config_path(name: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock is after Unix epoch")
            .as_nanos();
        std::env::temp_dir()
            .join(format!("pantau-{name}-{}-{nonce}", std::process::id()))
            .join("config.json")
    }

    #[test]
    fn calculates_manual_power_psu_loss_and_total() {
        let config = PowerConfig {
            hdd: 5.0,
            motherboard: 20.0,
            cpu_fan: 2.0,
            hd6670: 15.0,
            monitor: 30.0,
            psu_efficiency: 75.0,
        };
        let power = calculate_power(Some(20.0), Some(10.0), &config).unwrap();
        assert_eq!(power.measured, 30.0);
        assert_eq!(power.manual, 42.0);
        assert_eq!(power.inside, 72.0);
        assert_eq!(power.psu_loss, 24.0);
        assert_eq!(power.total, 126.0);
        assert_eq!(calculate_power(None, Some(10.0), &config), None);
        assert_eq!(calculate_power(Some(20.0), None, &config), None);
    }

    #[test]
    fn reads_missing_or_malformed_config_as_defaults() {
        let path = temporary_config_path("config-default");
        assert_eq!(read_power_config(&path).unwrap(), PowerConfig::default());

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ invalid json").unwrap();
        assert_eq!(read_power_config(&path).unwrap(), PowerConfig::default());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn reads_valid_config_and_rejects_invalid_values_to_defaults() {
        let path = temporary_config_path("config-values");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"hdd":4.5,"motherboard":10.0,"cpu_fan":2.0,"hd6670":12.0,"monitor":40.0,"psu_efficiency":82.0}"#,
        )
        .unwrap();
        let config = read_power_config(&path).unwrap();
        assert_eq!(config.hdd, 4.5);
        assert_eq!(config.monitor, 40.0);
        assert_eq!(config.psu_efficiency, 82.0);

        std::fs::write(&path, r#"{"psu_efficiency":120.0}"#).unwrap();
        assert_eq!(read_power_config(&path).unwrap(), PowerConfig::default());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn parses_decimal_comma_and_computes_graph_ceiling() {
        assert_eq!(parse_power_value(" 12,5 ").unwrap(), 12.5);
        assert_eq!(power_graph_maximum(165.0), 250.0);
        assert_eq!(power_graph_maximum(250.0), 250.0);
        assert_eq!(power_graph_maximum(263.0), 300.0);
        assert_eq!(power_graph_maximum(300.0), 300.0);
    }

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
            ("Label19", "GPU Core Load (P106-100)"),
            ("ValueRaw19", "0.0"),
            ("Label20", P106_FAN_PERCENT_LABEL),
            ("ValueRaw20", "40"),
            ("Label21", HD6670_FAN_PWM_LABEL),
            ("ValueRaw21", "39"),
            ("Label7", "Drive Temperature"),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value.to_owned()));

        let values = parse_vsb_values(entries);

        assert_eq!(values.get(CORE_USAGE_LABEL), Some(&27.9));
        assert_eq!(values.get(MEMORY_LOAD_LABEL), Some(&70.0));
        assert_eq!(values.get(P106_FAN_PERCENT_LABEL), Some(&40.0));
        assert_eq!(values.get(HD6670_FAN_PWM_LABEL), Some(&39.0));
        assert!(!values.contains_key("GPU Fan PWM (HD6670)"));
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
    fn detects_two_disks_from_activity_labels_and_matches_temperature_suffixes() {
        let values = HashMap::from([
            (
                format!("{DISK_ACTIVITY_LABEL_PREFIX}HGST HTS545050A7E680)"),
                12.0,
            ),
            (
                format!("{DISK_AIRFLOW_TEMPERATURE_LABEL_PREFIX}HGST HTS545050A7E680)"),
                35.0,
            ),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}WD1602ABYS)"), 7.0),
            (
                format!("{DISK_TEMPERATURE_LABEL_PREFIX}WD1602ABYS-serial-suffix)"),
                41.0,
            ),
        ]);

        let disks = detect_physical_disks(&values);

        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].name, "WD1602ABYS");
        assert_eq!(disks[0].temperature, Some(41.0));
        assert_eq!(disks[1].name, "HGST HTS545050A7E680");
        assert_eq!(disks[1].temperature, Some(35.0));
    }

    #[test]
    fn detects_three_disks_and_orders_new_models_after_wd_and_hgst() {
        let values = HashMap::from([
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}Other Disk B)"), 3.0),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}HGST Disk)"), 2.0),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}WD Disk)"), 1.0),
        ]);

        let disks = detect_physical_disks(&values);

        assert_eq!(
            disks
                .iter()
                .map(|disk| disk.name.as_str())
                .collect::<Vec<_>>(),
            ["WD Disk", "HGST Disk", "Other Disk B"]
        );
        assert!(disks.iter().all(|disk| disk.temperature.is_none()));
    }

    #[test]
    fn detects_four_disks_and_alphabetizes_new_models() {
        let values = HashMap::from([
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}Zeta)"), 4.0),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}WD Disk)"), 1.0),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}Alpha)"), 3.0),
            (format!("{DISK_ACTIVITY_LABEL_PREFIX}HGST Disk)"), 2.0),
        ]);

        let disks = detect_physical_disks(&values);

        assert_eq!(
            disks
                .iter()
                .map(|disk| disk.name.as_str())
                .collect::<Vec<_>>(),
            ["WD Disk", "HGST Disk", "Alpha", "Zeta"]
        );
    }

    #[test]
    fn disk_kind_uses_bus_and_seek_penalty_without_guessing_on_failures() {
        assert_eq!(
            disk_type_label(Some(NVME_BUS_TYPE), Some(true)),
            Some("NVMe")
        );
        assert_eq!(disk_type_label(Some(3), Some(false)), Some("SSD"));
        assert_eq!(disk_type_label(Some(3), Some(true)), Some("HDD"));
        assert_eq!(disk_type_label(Some(3), None), None);
        assert_eq!(disk_type_label(None, Some(false)), None);
    }

    #[test]
    fn disk_type_match_ignores_whitespace_and_case_and_rejects_ambiguity() {
        let device = DiskTypeDescriptor {
            model: "  Wd 1602ABYS-18B7A0 ".to_owned(),
            bus_type: Some(3),
            incurs_seek_penalty: Some(true),
        };
        assert_eq!(
            match_disk_type("wd1602abys", &[device.clone()]),
            Some("HDD")
        );
        assert_eq!(match_disk_type("unmatched", &[device.clone()]), None);
        assert_eq!(
            match_disk_type("WD1602ABYS", &[device.clone(), device]),
            None
        );
    }
}
