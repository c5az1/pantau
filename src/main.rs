#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use slint::{ComponentHandle, LogicalSize, ModelRc, PhysicalPosition, Timer, TimerMode, VecModel};
#[cfg(windows)]
use std::cell::Cell;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};

slint::include_modules!();

const HISTORY_CAPACITY: usize = 60;

fn next_font_scale(current: f32, direction: i32) -> f32 {
    (((current + direction as f32 * 0.1) * 10.0).round() / 10.0).clamp(0.8, 1.1)
}

#[derive(Default)]
struct ChartHistories {
    core: VecDeque<f32>,
    temperatures: VecDeque<f32>,
    power: VecDeque<f32>,
    memory: VecDeque<f32>,
    p106_load: VecDeque<f32>,
    p106_temperature: VecDeque<f32>,
    p106_power: VecDeque<f32>,
    hd6670_load: VecDeque<f32>,
    hd6670_temperature: VecDeque<f32>,
    intel_load: VecDeque<f32>,
    intel_memory: VecDeque<f32>,
    measured_power: VecDeque<f32>,
    disks: HashMap<String, VecDeque<f32>>,
}

#[derive(Default)]
struct DiskChartState {
    disks: Vec<pantau::PhysicalDiskReading>,
    kinds: Vec<Option<String>>,
    viewbox_widths: Vec<f32>,
}

fn append_sample(history: &mut VecDeque<f32>, value: f64, maximum: f64) {
    history.push_back(value.clamp(0.0, maximum) as f32);
    if history.len() > HISTORY_CAPACITY {
        history.pop_front();
    }
}

fn samples(history: &VecDeque<f32>) -> Vec<f32> {
    history.iter().copied().collect()
}

fn window_size(ui: &MainWindow) -> (f32, f32) {
    let window = ui.window();
    let scale = window.scale_factor();
    let size = window.size();
    (size.width as f32 / scale, size.height as f32 / scale)
}

fn path_commands(history: &VecDeque<f32>, positions: &[f32], maximum: f32) -> (String, String) {
    let (Some(first_value), Some(first_x), Some(last_x)) =
        (history.front(), positions.first(), positions.last())
    else {
        return (String::new(), String::new());
    };

    let first_y = 100.0 - first_value * 100.0 / maximum;
    let points = history
        .iter()
        .zip(positions)
        .map(|(value, x)| format!("L {x:.3} {:.3}", 100.0 - value * 100.0 / maximum))
        .collect::<Vec<_>>()
        .join(" ");
    let line = format!("M {first_x:.3} {first_y:.3} {points}");
    let area = format!("{line} L {last_x:.3} 100 L {first_x:.3} 100 Z");
    (line, area)
}

fn set_chart_data(
    ui: &MainWindow,
    histories: &ChartHistories,
    cpu_width: f32,
    gpu_width: f32,
    measured_width: f32,
) {
    let core_positions = pantau::sample_positions(cpu_width, histories.core.len());
    ui.set_core_sample_positions(ModelRc::new(VecModel::from(core_positions.clone())));
    let (line, area) = path_commands(&histories.core, &core_positions, 100.0);
    ui.set_core_line_commands(line.into());
    ui.set_core_area_commands(area.into());

    let temperature_positions = pantau::sample_positions(cpu_width, histories.temperatures.len());
    ui.set_temperature_sample_positions(ModelRc::new(VecModel::from(
        temperature_positions.clone(),
    )));
    let (line, area) = path_commands(&histories.temperatures, &temperature_positions, 100.0);
    ui.set_temperature_line_commands(line.into());
    ui.set_temperature_area_commands(area.into());

    let power_positions = pantau::sample_positions(cpu_width, histories.power.len());
    ui.set_power_sample_positions(ModelRc::new(VecModel::from(power_positions.clone())));
    let (line, area) = path_commands(&histories.power, &power_positions, 60.0);
    ui.set_power_line_commands(line.into());
    ui.set_power_area_commands(area.into());

    let memory_positions = pantau::sample_positions(cpu_width, histories.memory.len());
    ui.set_memory_sample_positions(ModelRc::new(VecModel::from(memory_positions.clone())));
    let (line, area) = path_commands(&histories.memory, &memory_positions, 100.0);
    ui.set_memory_line_commands(line.into());
    ui.set_memory_area_commands(area.into());

    let p106_load_positions = pantau::sample_positions(gpu_width, histories.p106_load.len());
    ui.set_p106_load_sample_positions(ModelRc::new(VecModel::from(p106_load_positions.clone())));
    let (line, area) = path_commands(&histories.p106_load, &p106_load_positions, 100.0);
    ui.set_p106_load_line_commands(line.into());
    ui.set_p106_load_area_commands(area.into());

    let p106_temperature_positions =
        pantau::sample_positions(gpu_width, histories.p106_temperature.len());
    ui.set_p106_temperature_sample_positions(ModelRc::new(VecModel::from(
        p106_temperature_positions.clone(),
    )));
    let (line, area) = path_commands(
        &histories.p106_temperature,
        &p106_temperature_positions,
        100.0,
    );
    ui.set_p106_temperature_line_commands(line.into());
    ui.set_p106_temperature_area_commands(area.into());

    let p106_power_positions = pantau::sample_positions(gpu_width, histories.p106_power.len());
    ui.set_p106_power_sample_positions(ModelRc::new(VecModel::from(p106_power_positions.clone())));
    let (line, area) = path_commands(&histories.p106_power, &p106_power_positions, 60.0);
    ui.set_p106_power_line_commands(line.into());
    ui.set_p106_power_area_commands(area.into());

    let hd6670_load_positions = pantau::sample_positions(gpu_width, histories.hd6670_load.len());
    ui.set_hd6670_load_sample_positions(ModelRc::new(VecModel::from(
        hd6670_load_positions.clone(),
    )));
    let (line, area) = path_commands(&histories.hd6670_load, &hd6670_load_positions, 100.0);
    ui.set_hd6670_load_line_commands(line.into());
    ui.set_hd6670_load_area_commands(area.into());

    let hd6670_temperature_positions =
        pantau::sample_positions(gpu_width, histories.hd6670_temperature.len());
    ui.set_hd6670_temperature_sample_positions(ModelRc::new(VecModel::from(
        hd6670_temperature_positions.clone(),
    )));
    let (line, area) = path_commands(
        &histories.hd6670_temperature,
        &hd6670_temperature_positions,
        100.0,
    );
    ui.set_hd6670_temperature_line_commands(line.into());
    ui.set_hd6670_temperature_area_commands(area.into());

    let intel_load_positions = pantau::sample_positions(gpu_width, histories.intel_load.len());
    ui.set_intel_load_sample_positions(ModelRc::new(VecModel::from(intel_load_positions.clone())));
    let (line, area) = path_commands(&histories.intel_load, &intel_load_positions, 100.0);
    ui.set_intel_load_line_commands(line.into());
    ui.set_intel_load_area_commands(area.into());

    let intel_memory_positions = pantau::sample_positions(gpu_width, histories.intel_memory.len());
    ui.set_intel_memory_sample_positions(ModelRc::new(VecModel::from(
        intel_memory_positions.clone(),
    )));
    let (line, area) = path_commands(&histories.intel_memory, &intel_memory_positions, 1024.0);
    ui.set_intel_memory_line_commands(line.into());
    ui.set_intel_memory_area_commands(area.into());

    let measured_positions =
        pantau::sample_positions(measured_width, histories.measured_power.len());
    ui.set_measured_power_sample_positions(ModelRc::new(VecModel::from(
        measured_positions.clone(),
    )));
    let highest = histories
        .measured_power
        .iter()
        .copied()
        .fold(0.0_f32, f32::max) as f64;
    let maximum = pantau::power_graph_maximum(highest) as f32;
    let (line, area) = path_commands(&histories.measured_power, &measured_positions, maximum);
    ui.set_measured_power_line_commands(line.into());
    ui.set_measured_power_area_commands(area.into());
    ui.set_measured_power_maximum(maximum);
    ui.set_measured_power_axis_maximum(format!("{maximum:.0}").into());
}

fn disk_chart_items(
    ui: &MainWindow,
    histories: &ChartHistories,
    state: &DiskChartState,
) -> Vec<PhysicalDiskItem> {
    state
        .disks
        .iter()
        .zip(state.kinds.iter())
        .enumerate()
        .map(|(index, (disk, kind))| {
            let history = histories.disks.get(&disk.name).cloned().unwrap_or_default();
            let viewbox_width = state
                .viewbox_widths
                .get(index)
                .copied()
                .unwrap_or_else(|| ui.get_disk_plot_viewbox_width());
            let positions = pantau::sample_positions(viewbox_width, history.len());
            let (line, area) = path_commands(&history, &positions, 100.0);
            PhysicalDiskItem {
                name: disk.name.clone().into(),
                kind: kind.as_deref().unwrap_or("").into(),
                temperature: disk
                    .temperature
                    .map(|value| format!("{} °C", pantau::format_compact_decimal(value, 1)))
                    .unwrap_or_else(|| "—".to_owned())
                    .into(),
                activity: format!("{} %", pantau::format_decimal(disk.activity, 1)).into(),
                samples: ModelRc::new(VecModel::from(samples(&history))),
                line_commands: line.into(),
                area_commands: area.into(),
            }
        })
        .collect()
}

fn clear_sensor_histories(ui: &MainWindow, history: &RefCell<ChartHistories>) {
    let mut histories = history.borrow_mut();
    *histories = ChartHistories::default();
    set_chart_data(
        ui,
        &histories,
        ui.get_plot_viewbox_width(),
        ui.get_gpu_plot_viewbox_width(),
        ui.get_measured_plot_viewbox_width(),
    );
    let empty_samples = || ModelRc::new(VecModel::from(Vec::<f32>::new()));
    ui.set_core_samples(empty_samples());
    ui.set_temperature_samples(empty_samples());
    ui.set_power_samples(empty_samples());
    ui.set_memory_samples(empty_samples());
    ui.set_p106_load_samples(empty_samples());
    ui.set_p106_temperature_samples(empty_samples());
    ui.set_p106_power_samples(empty_samples());
    ui.set_hd6670_load_samples(empty_samples());
    ui.set_hd6670_temperature_samples(empty_samples());
    ui.set_intel_load_samples(empty_samples());
    ui.set_intel_memory_samples(empty_samples());
    ui.set_measured_power_samples(empty_samples());
}

fn reset_sensor_display(
    ui: &MainWindow,
    history: &RefCell<ChartHistories>,
    config: &pantau::PowerConfig,
) {
    clear_sensor_histories(ui, history);
    ui.set_core_reading("—".into());
    ui.set_temperature_reading("—".into());
    ui.set_power_reading("—".into());
    ui.set_memory_reading("—".into());
    ui.set_fan_reading("— RPM".into());
    ui.set_p106_load_reading("— %".into());
    ui.set_p106_temperature_reading("— °C".into());
    ui.set_p106_power_reading("— W".into());
    ui.set_hd6670_load_reading("— %".into());
    ui.set_hd6670_temperature_reading("— °C".into());
    ui.set_hd6670_pwm_reading("PWM —".into());
    ui.set_intel_load_reading("— %".into());
    ui.set_intel_memory_reading("— MB".into());
    ui.set_measured_power_reading("—".into());
    ui.set_measured_power_detail_one(
        format!(
            "terukur — · manual {}",
            pantau::format_compact_decimal(config.manual_inside(), 1)
        )
        .into(),
    );
    ui.set_measured_power_detail_two("PSU —".into());
    ui.set_measured_power_detail_three(
        format!(
            "monitor {} W",
            pantau::format_compact_decimal(config.monitor, 1)
        )
        .into(),
    );
    ui.set_gpu_fan_reading("—".into());
    ui.set_p106_fan_reading("—".into());
}

#[cfg(windows)]
fn set_windows_icon(window: &slint::Window) -> Result<(), String> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED,
            WM_SETICON,
        },
    };

    let window_handle = window.window_handle();
    let handle = window_handle
        .window_handle()
        .map_err(|error| error.to_string())?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return Err("backend tidak menyediakan HWND Windows".to_owned());
    };
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let icon = LoadImageW(
            instance,
            1usize as *const u16,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        if icon.is_null() {
            return Err("resource ikon tidak ditemukan di pantau.exe".to_owned());
        }
        let hwnd = handle.hwnd.get() as *mut std::ffi::c_void;
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
    }
    Ok(())
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    ui.window().set_size(LogicalSize::new(500.0, 660.0));
    #[cfg(windows)]
    let startup_sync_error = Rc::new(Cell::new(pantau::registry::refresh_startup_path().is_err()));
    #[cfg(windows)]
    let config_result = pantau::power_config_path()
        .and_then(|path| pantau::read_power_config(&path).map(|config| (config, Some(path))));
    #[cfg(not(windows))]
    let config_result: std::io::Result<(pantau::PowerConfig, Option<std::path::PathBuf>)> =
        Ok((pantau::PowerConfig::default(), None));
    let (initial_config, config_file, config_error) = match config_result {
        Ok((config, path)) => (config, path, None),
        Err(error) => (
            pantau::PowerConfig::default(),
            None,
            Some(error.to_string()),
        ),
    };
    let power_config = Rc::new(RefCell::new(initial_config));
    let history = Rc::new(RefCell::new(ChartHistories::default()));
    let disk_chart_state = Rc::new(RefCell::new(DiskChartState::default()));
    ui.set_core_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_temperature_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_power_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_memory_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_p106_load_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_p106_temperature_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_p106_power_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_hd6670_load_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_hd6670_temperature_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_intel_load_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_intel_memory_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_measured_power_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_core_reading("—".into());
    ui.set_temperature_reading("—".into());
    ui.set_power_reading("—".into());
    ui.set_memory_reading("—".into());
    ui.set_fan_reading("— RPM".into());
    ui.set_p106_load_reading("— %".into());
    ui.set_p106_temperature_reading("— °C".into());
    ui.set_p106_power_reading("— W".into());
    ui.set_hd6670_load_reading("— %".into());
    ui.set_hd6670_temperature_reading("— °C".into());
    ui.set_hd6670_pwm_reading("PWM —".into());
    ui.set_intel_load_reading("— %".into());
    ui.set_intel_memory_reading("— MB".into());
    ui.set_measured_power_reading("—".into());
    ui.set_measured_power_detail_one("terukur — · manual 0".into());
    ui.set_measured_power_detail_two("PSU —".into());
    ui.set_measured_power_detail_three("monitor 0 W".into());
    ui.set_measured_power_maximum(100.0);
    ui.set_measured_power_axis_maximum("100".into());
    ui.set_gpu_fan_reading("—".into());
    ui.set_p106_fan_reading("—".into());
    ui.set_physical_disks(ModelRc::new(VecModel::from(Vec::<PhysicalDiskItem>::new())));
    ui.set_logical_drives(ModelRc::new(
        VecModel::from(Vec::<DriveActivityItem>::new()),
    ));

    let weak_ui = ui.as_weak();
    ui.on_drag(move |dx, dy| {
        if let Some(ui) = weak_ui.upgrade() {
            let window = ui.window();
            let (scale, position) = (window.scale_factor(), window.position());
            window.set_position(PhysicalPosition::new(
                position.x + (dx * scale) as i32,
                position.y + (dy * scale) as i32,
            ));
        }
    });

    let weak_ui = ui.as_weak();
    ui.on_resize_by(move |dx, dy| {
        if let Some(ui) = weak_ui.upgrade() {
            let (width, height) = window_size(&ui);
            ui.window().set_size(LogicalSize::new(
                (width + dx).max(360.0),
                (height + dy).max(640.0),
            ));
        }
    });

    let weak_ui = ui.as_weak();
    ui.on_zoom(move |direction| {
        if let Some(ui) = weak_ui.upgrade() {
            let scale = next_font_scale(ui.get_font_scale(), direction);
            ui.set_font_scale(scale);
        }
    });

    #[cfg(windows)]
    let (weak_ui, open_power_config, open_startup_sync_error) = (
        ui.as_weak(),
        power_config.clone(),
        startup_sync_error.clone(),
    );
    #[cfg(not(windows))]
    let (weak_ui, open_power_config) = (ui.as_weak(), power_config.clone());
    ui.on_open_power_settings(move || {
        if let Some(ui) = weak_ui.upgrade() {
            let config = open_power_config.borrow();
            ui.set_hdd_input(pantau::format_compact_decimal(config.hdd, 1).into());
            ui.set_motherboard_input(pantau::format_compact_decimal(config.motherboard, 1).into());
            ui.set_cpu_fan_input(pantau::format_compact_decimal(config.cpu_fan, 1).into());
            ui.set_hd6670_input(pantau::format_compact_decimal(config.hd6670, 1).into());
            ui.set_monitor_input(pantau::format_compact_decimal(config.monitor, 1).into());
            ui.set_psu_efficiency_input(
                pantau::format_compact_decimal(config.psu_efficiency, 1).into(),
            );
            #[cfg(windows)]
            match pantau::registry::startup_command() {
                Ok(command) => {
                    ui.set_startup_with_windows(command.is_some());
                    ui.set_startup_settings_message(
                        if open_startup_sync_error.get() {
                            "Gagal memperbarui lokasi startup"
                        } else {
                            ""
                        }
                        .into(),
                    );
                }
                Err(_) => {
                    ui.set_startup_with_windows(false);
                    ui.set_startup_settings_message("Gagal membaca pengaturan startup".into());
                }
            }
            #[cfg(not(windows))]
            {
                ui.set_startup_with_windows(false);
                ui.set_startup_settings_message("Hanya tersedia di Windows".into());
            }
            ui.set_power_settings_visible(true);
        }
    });

    #[cfg(windows)]
    let (weak_ui, save_power_config, config_file, startup_sync_error) = (
        ui.as_weak(),
        power_config.clone(),
        config_file.clone(),
        startup_sync_error,
    );
    #[cfg(not(windows))]
    let (weak_ui, save_power_config, config_file) =
        (ui.as_weak(), power_config.clone(), config_file.clone());
    ui.on_save_power_settings(
        move |hdd, motherboard, cpu_fan, hd6670, monitor, efficiency, startup_enabled| {
            let values = [
                pantau::parse_power_value(hdd.as_str()),
                pantau::parse_power_value(motherboard.as_str()),
                pantau::parse_power_value(cpu_fan.as_str()),
                pantau::parse_power_value(hd6670.as_str()),
                pantau::parse_power_value(monitor.as_str()),
                pantau::parse_power_value(efficiency.as_str()),
            ];
            let parsed = values.into_iter().collect::<Result<Vec<_>, _>>();
            let config = match parsed {
                Ok(values) => pantau::PowerConfig {
                    hdd: values[0],
                    motherboard: values[1],
                    cpu_fan: values[2],
                    hd6670: values[3],
                    monitor: values[4],
                    psu_efficiency: values[5],
                },
                Err(error) => {
                    if let Some(ui) = weak_ui.upgrade() {
                        ui.set_status(format!("Pengaturan daya tidak valid: {error}").into());
                    }
                    return;
                }
            };
            if !(50.0..=100.0).contains(&config.psu_efficiency) {
                if let Some(ui) = weak_ui.upgrade() {
                    ui.set_status("Efisiensi PSU harus 50-100%".into());
                }
                return;
            }

            let Some(path) = config_file.as_deref() else {
                if let Some(ui) = weak_ui.upgrade() {
                    ui.set_status("Gagal menyimpan: lokasi APPDATA tidak tersedia".into());
                }
                return;
            };

            #[cfg(windows)]
            let previous_startup = match pantau::registry::startup_command() {
                Ok(command) => command,
                Err(_) => {
                    if let Some(ui) = weak_ui.upgrade() {
                        ui.set_startup_settings_message("Gagal membaca pengaturan startup".into());
                    }
                    return;
                }
            };
            #[cfg(windows)]
            if pantau::registry::set_startup_enabled(startup_enabled).is_err() {
                if let Some(ui) = weak_ui.upgrade() {
                    ui.set_startup_settings_message("Gagal menyimpan pengaturan startup".into());
                }
                return;
            }
            #[cfg(not(windows))]
            let _ = startup_enabled;

            if let Err(error) = pantau::write_power_config(path, &config) {
                #[cfg(windows)]
                if pantau::registry::set_startup_command(previous_startup.as_deref()).is_err() {
                    if let Some(ui) = weak_ui.upgrade() {
                        ui.set_startup_settings_message(
                            "Gagal memulihkan pengaturan startup".into(),
                        );
                    }
                    return;
                }
                if let Some(ui) = weak_ui.upgrade() {
                    ui.set_status(format!("Gagal menyimpan config daya: {error}").into());
                }
                return;
            }
            #[cfg(windows)]
            startup_sync_error.set(false);
            *save_power_config.borrow_mut() = config;
            if let Some(ui) = weak_ui.upgrade() {
                ui.set_startup_settings_message("".into());
                ui.set_power_settings_visible(false);
                ui.set_status("Pengaturan daya tersimpan".into());
            }
        },
    );

    let (weak_ui, chart_history) = (ui.as_weak(), history.clone());
    ui.on_chart_width_changed(move |width| {
        if let Some(ui) = weak_ui.upgrade() {
            set_chart_data(
                &ui,
                &chart_history.borrow(),
                width,
                ui.get_gpu_plot_viewbox_width(),
                ui.get_measured_plot_viewbox_width(),
            );
        }
    });

    let (weak_ui, chart_history) = (ui.as_weak(), history.clone());
    ui.on_gpu_chart_width_changed(move |width| {
        if let Some(ui) = weak_ui.upgrade() {
            set_chart_data(
                &ui,
                &chart_history.borrow(),
                ui.get_plot_viewbox_width(),
                width,
                ui.get_measured_plot_viewbox_width(),
            );
        }
    });

    let (weak_ui, chart_history) = (ui.as_weak(), history.clone());
    ui.on_measured_chart_width_changed(move |width| {
        if let Some(ui) = weak_ui.upgrade() {
            set_chart_data(
                &ui,
                &chart_history.borrow(),
                ui.get_plot_viewbox_width(),
                ui.get_gpu_plot_viewbox_width(),
                width,
            );
        }
    });

    let (weak_ui, chart_history, disk_state) =
        (ui.as_weak(), history.clone(), disk_chart_state.clone());
    ui.on_disk_chart_width_changed(move |index, width| {
        if let Some(ui) = weak_ui.upgrade() {
            let disks = {
                let mut state = disk_state.borrow_mut();
                if let Ok(index) = usize::try_from(index) {
                    if let Some(viewbox_width) = state.viewbox_widths.get_mut(index) {
                        *viewbox_width = width;
                    }
                }
                disk_chart_items(&ui, &chart_history.borrow(), &state)
            };
            ui.set_physical_disks(ModelRc::new(VecModel::from(disks)));
        }
    });

    #[cfg(windows)]
    ui.set_status("HKCU\\Software\\HWiNFO64\\VSB".into());
    #[cfg(not(windows))]
    ui.set_status("Data registry hanya tersedia di Windows".into());
    if let Some(error) = config_error {
        ui.set_status(format!("Gagal membaca config daya: {error}").into());
    }

    #[cfg(windows)]
    if let Err(error) = set_windows_icon(&ui.window()) {
        ui.set_status(format!("Gagal memasang ikon jendela: {error}").into());
    }

    #[cfg(windows)]
    let mut disk_activity = pantau::disk_activity::DiskActivityMonitor::new();

    #[cfg(windows)]
    let mut disk_type_detector = pantau::disk_types::WindowsDiskTypeDetector::new();

    let (weak_ui, power_config, disk_state) =
        (ui.as_weak(), power_config.clone(), disk_chart_state.clone());
    let mut current_disk_names = Vec::<String>::new();
    let mut current_disk_kinds = Vec::<Option<String>>::new();
    let mut previous_physical_rows = 2;
    let mut previous_logical_rows = 1;
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        #[cfg(windows)]
        let readings = match pantau::registry::hwinfo_is_running() {
            Ok(true) => pantau::registry::read_vsb_values()
                .map(Some)
                .map_err(|error| error.to_string()),
            Ok(false) => Ok(None),
            Err(error) => Err(error.to_string()),
        };
        #[cfg(not(windows))]
        let readings: Result<Option<std::collections::HashMap<String, f64>>, String> = Ok(None);

        #[cfg(windows)]
        let disk_readings = match &mut disk_activity {
            Ok(monitor) => monitor.read_activity(),
            Err(error) => Err(error.clone()),
        };
        #[cfg(not(windows))]
        let disk_readings: Result<Vec<(char, Option<f64>)>, String> = Ok(Vec::new());

        let Some(ui) = weak_ui.upgrade() else {
            return;
        };

        match readings {
            Ok(Some(values)) => {
                let core = values.get(pantau::CORE_USAGE_LABEL).copied();
                let temperature = values.get("Core Temperatures").copied();
                let power = values.get("CPU Package Power").copied();
                let memory = values.get(pantau::MEMORY_LOAD_LABEL).copied();
                let fan = values.get("CPU FAN").copied();
                let p106_load = values.get(pantau::P106_CORE_LOAD_LABEL).copied();
                let p106_temperature = values.get(pantau::P106_TEMPERATURE_LABEL).copied();
                let p106_power = values.get(pantau::P106_POWER_LABEL).copied();
                let p106_fan_rpm = values.get(pantau::P106_FAN_RPM_LABEL).copied();
                let p106_fan_percent = values.get(pantau::P106_FAN_PERCENT_LABEL).copied();
                let hd6670_load = values.get(pantau::HD6670_D3D_USAGE_LABEL).copied();
                let hd6670_temperature = values.get(pantau::HD6670_TEMPERATURE_LABEL).copied();
                let hd6670_pwm = values.get(pantau::HD6670_FAN_PWM_LABEL).copied();
                let intel_load = values.get(pantau::INTEL_HD530_D3D_USAGE_LABEL).copied();
                let intel_memory = values.get(pantau::INTEL_HD530_D3D_MEMORY_LABEL).copied();
                let config = power_config.borrow().clone();
                let breakdown = pantau::calculate_power(power, p106_power, &config);
                let disks = pantau::detect_physical_disks(&values);
                let disk_names = disks
                    .iter()
                    .map(|disk| disk.name.clone())
                    .collect::<Vec<_>>();
                if disk_names != current_disk_names {
                    #[cfg(windows)]
                    {
                        current_disk_kinds = disk_type_detector.refresh(&disk_names);
                    }
                    #[cfg(not(windows))]
                    {
                        current_disk_kinds = vec![None; disk_names.len()];
                    }
                    current_disk_names = disk_names;
                }
                {
                    let mut state = disk_state.borrow_mut();
                    state
                        .viewbox_widths
                        .resize(disks.len(), ui.get_disk_plot_viewbox_width());
                    state.disks = disks.clone();
                    state.kinds = current_disk_kinds.clone();
                }

                let disk_items;
                {
                    let mut histories = history.borrow_mut();
                    if let Some(value) = core {
                        append_sample(&mut histories.core, value, 100.0);
                    }
                    if let Some(value) = temperature {
                        append_sample(&mut histories.temperatures, value, 100.0);
                    }
                    if let Some(value) = power {
                        append_sample(&mut histories.power, value, 60.0);
                    }
                    if let Some(value) = memory {
                        append_sample(&mut histories.memory, value, 100.0);
                    }
                    if let Some(value) = p106_load {
                        append_sample(&mut histories.p106_load, value, 100.0);
                    }
                    if let Some(value) = p106_temperature {
                        append_sample(&mut histories.p106_temperature, value, 100.0);
                    }
                    if let Some(value) = p106_power {
                        append_sample(&mut histories.p106_power, value, 60.0);
                    }
                    if let Some(value) = hd6670_load {
                        append_sample(&mut histories.hd6670_load, value, 100.0);
                    }
                    if let Some(value) = hd6670_temperature {
                        append_sample(&mut histories.hd6670_temperature, value, 100.0);
                    }
                    if let Some(value) = intel_load {
                        append_sample(&mut histories.intel_load, value, 100.0);
                    }
                    if let Some(value) = intel_memory {
                        append_sample(&mut histories.intel_memory, value, 1024.0);
                    }
                    if let Some(value) = breakdown.map(|power| power.total) {
                        append_sample(
                            &mut histories.measured_power,
                            value,
                            pantau::power_graph_maximum(value),
                        );
                    }
                    histories
                        .disks
                        .retain(|name, _| disks.iter().any(|disk| disk.name == *name));
                    for disk in &disks {
                        append_sample(
                            histories.disks.entry(disk.name.clone()).or_default(),
                            disk.activity,
                            100.0,
                        );
                    }

                    set_chart_data(
                        &ui,
                        &histories,
                        ui.get_plot_viewbox_width(),
                        ui.get_gpu_plot_viewbox_width(),
                        ui.get_measured_plot_viewbox_width(),
                    );
                    disk_items = disk_chart_items(&ui, &histories, &disk_state.borrow());
                    ui.set_core_samples(ModelRc::new(VecModel::from(samples(&histories.core))));
                    ui.set_temperature_samples(ModelRc::new(VecModel::from(samples(
                        &histories.temperatures,
                    ))));
                    ui.set_power_samples(ModelRc::new(VecModel::from(samples(&histories.power))));
                    ui.set_memory_samples(ModelRc::new(VecModel::from(samples(&histories.memory))));
                    ui.set_p106_load_samples(ModelRc::new(VecModel::from(samples(
                        &histories.p106_load,
                    ))));
                    ui.set_p106_temperature_samples(ModelRc::new(VecModel::from(samples(
                        &histories.p106_temperature,
                    ))));
                    ui.set_p106_power_samples(ModelRc::new(VecModel::from(samples(
                        &histories.p106_power,
                    ))));
                    ui.set_hd6670_load_samples(ModelRc::new(VecModel::from(samples(
                        &histories.hd6670_load,
                    ))));
                    ui.set_hd6670_temperature_samples(ModelRc::new(VecModel::from(samples(
                        &histories.hd6670_temperature,
                    ))));
                    ui.set_intel_load_samples(ModelRc::new(VecModel::from(samples(
                        &histories.intel_load,
                    ))));
                    ui.set_intel_memory_samples(ModelRc::new(VecModel::from(samples(
                        &histories.intel_memory,
                    ))));
                    ui.set_measured_power_samples(ModelRc::new(VecModel::from(samples(
                        &histories.measured_power,
                    ))));
                }
                ui.set_physical_disks(ModelRc::new(VecModel::from(disk_items)));

                ui.set_core_reading(
                    core.map(|value| format!("{} %", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_temperature_reading(
                    temperature
                        .map(|value| format!("{} °C", pantau::format_compact_decimal(value, 1)))
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_power_reading(
                    power
                        .map(|value| format!("{} W", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_memory_reading(
                    memory
                        .map(|value| format!("{} %", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_fan_reading(
                    fan.map(|value| format!("{} RPM", pantau::format_grouped_integer(value)))
                        .unwrap_or_else(|| "— RPM".to_owned())
                        .into(),
                );
                ui.set_p106_load_reading(
                    p106_load
                        .map(|value| format!("{} %", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "— %".to_owned())
                        .into(),
                );
                ui.set_p106_temperature_reading(
                    p106_temperature
                        .map(|value| format!("{} °C", pantau::format_compact_decimal(value, 1)))
                        .unwrap_or_else(|| "— °C".to_owned())
                        .into(),
                );
                ui.set_p106_power_reading(
                    p106_power
                        .map(|value| format!("{} W", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "— W".to_owned())
                        .into(),
                );
                ui.set_hd6670_load_reading(
                    hd6670_load
                        .map(|value| format!("{} %", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "— %".to_owned())
                        .into(),
                );
                ui.set_hd6670_temperature_reading(
                    hd6670_temperature
                        .map(|value| format!("{} °C", pantau::format_compact_decimal(value, 1)))
                        .unwrap_or_else(|| "— °C".to_owned())
                        .into(),
                );
                ui.set_hd6670_pwm_reading(
                    hd6670_pwm
                        .map(|value| format!("PWM {}%", pantau::format_grouped_integer(value)))
                        .unwrap_or_else(|| "PWM —".to_owned())
                        .into(),
                );
                ui.set_intel_load_reading(
                    intel_load
                        .map(|value| format!("{} %", pantau::format_decimal(value, 1)))
                        .unwrap_or_else(|| "— %".to_owned())
                        .into(),
                );
                ui.set_intel_memory_reading(
                    intel_memory
                        .map(|value| format!("{} MB", pantau::format_grouped_integer(value)))
                        .unwrap_or_else(|| "— MB".to_owned())
                        .into(),
                );
                ui.set_measured_power_reading(
                    breakdown
                        .map(|power| {
                            format!("{} W", pantau::format_compact_decimal(power.total, 1))
                        })
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_measured_power_detail_one(
                    format!(
                        "terukur {} · manual {}",
                        breakdown
                            .map(|power| pantau::format_compact_decimal(power.measured, 1))
                            .unwrap_or_else(|| "—".to_owned()),
                        pantau::format_compact_decimal(config.manual_inside(), 1)
                    )
                    .into(),
                );
                ui.set_measured_power_detail_two(
                    format!(
                        "PSU {}",
                        breakdown
                            .map(|power| pantau::format_compact_decimal(power.psu_loss, 1))
                            .unwrap_or_else(|| "—".to_owned())
                    )
                    .into(),
                );
                ui.set_measured_power_detail_three(
                    format!(
                        "monitor {} W",
                        pantau::format_compact_decimal(config.monitor, 1)
                    )
                    .into(),
                );
                ui.set_gpu_fan_reading(
                    p106_fan_rpm
                        .map(pantau::format_grouped_integer)
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                ui.set_p106_fan_reading(
                    p106_fan_percent
                        .map(pantau::format_grouped_integer)
                        .unwrap_or_else(|| "—".to_owned())
                        .into(),
                );
                if core.is_some() {
                    #[cfg(windows)]
                    ui.set_status("HKCU\\Software\\HWiNFO64\\VSB".into());
                } else {
                    #[cfg(windows)]
                    ui.set_status("Sensor Core Usage (i3 6100) tidak ditemukan".into());
                }
            }
            Ok(None) => {
                let config = power_config.borrow();
                reset_sensor_display(&ui, &history, &config);
                current_disk_names.clear();
                current_disk_kinds.clear();
                *disk_state.borrow_mut() = DiskChartState::default();
                ui.set_physical_disks(ModelRc::new(VecModel::from(Vec::<PhysicalDiskItem>::new())));
            }
            Err(error) => {
                let config = power_config.borrow();
                reset_sensor_display(&ui, &history, &config);
                current_disk_names.clear();
                current_disk_kinds.clear();
                *disk_state.borrow_mut() = DiskChartState::default();
                ui.set_physical_disks(ModelRc::new(VecModel::from(Vec::<PhysicalDiskItem>::new())));
                ui.set_status(format!("Gagal membaca registry: {error}").into());
            }
        }

        match disk_readings {
            Ok(readings) => {
                let drives = readings
                    .into_iter()
                    .map(|(letter, value)| DriveActivityItem {
                        letter: format!("{letter}:").into(),
                        reading: value
                            .map(|value| format!("{} %", pantau::format_decimal(value, 0)).into())
                            .unwrap_or_else(|| "—".into()),
                    })
                    .collect::<Vec<_>>();
                ui.set_logical_drives(ModelRc::new(VecModel::from(drives)));
            }
            Err(error) => {
                ui.set_logical_drives(ModelRc::new(
                    VecModel::from(Vec::<DriveActivityItem>::new()),
                ));
                ui.set_status(format!("Gagal membaca aktivitas disk: {error}").into());
            }
        }

        let physical_rows = ui.get_physical_disk_rows();
        let logical_rows = ui.get_logical_drive_rows();
        if physical_rows != previous_physical_rows || logical_rows != previous_logical_rows {
            let scale = ui.get_font_scale();
            let physical_step = ui.get_disk_card_row_height() + 4.0;
            let logical_step = 22.0 * scale + 4.0;
            let delta = (physical_rows - previous_physical_rows) as f32 * physical_step
                + (logical_rows - previous_logical_rows) as f32 * logical_step;
            let (width, height) = window_size(&ui);
            ui.window()
                .set_size(LogicalSize::new(width, (height + delta).max(640.0)));
            previous_physical_rows = physical_rows;
            previous_logical_rows = logical_rows;
        }
    });

    ui.run()
}

#[cfg(test)]
mod tests {
    use super::{next_font_scale, path_commands};
    use std::collections::VecDeque;

    #[test]
    fn font_scale_steps_and_stays_within_requested_bounds() {
        assert_eq!(next_font_scale(1.0, 1), 1.1);
        assert_eq!(next_font_scale(1.0, -1), 0.9);
        assert_eq!(next_font_scale(1.1, 1), 1.1);
        assert_eq!(next_font_scale(0.8, -1), 0.8);
    }

    #[test]
    fn filled_path_reuses_line_points_and_closes_at_the_baseline() {
        let history = VecDeque::from([50.0, 100.0]);
        let positions = [0.0, 100.0];
        let (line, area) = path_commands(&history, &positions, 100.0);

        assert_eq!(line, "M 0.000 50.000 L 0.000 50.000 L 100.000 0.000");
        assert_eq!(
            area,
            "M 0.000 50.000 L 0.000 50.000 L 100.000 0.000 L 100.000 100 L 0.000 100 Z"
        );
    }

    #[test]
    fn memory_load_is_formatted_as_a_one_decimal_percentage() {
        assert_eq!(pantau::format_decimal(70.0, 1), "70,0");
    }
}
