#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use slint::{ComponentHandle, LogicalSize, ModelRc, PhysicalPosition, Timer, TimerMode, VecModel};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

slint::include_modules!();

const HISTORY_CAPACITY: usize = 60;

fn next_font_scale(current: f32, direction: i32) -> f32 {
    (((current + direction as f32 * 0.1) * 10.0).round() / 10.0).clamp(0.8, 2.0)
}

#[derive(Default)]
struct ChartHistories {
    core: VecDeque<f32>,
    temperatures: VecDeque<f32>,
    power: VecDeque<f32>,
    memory: VecDeque<f32>,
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

fn set_chart_data(ui: &MainWindow, histories: &ChartHistories, width: f32) {
    let core_positions = pantau::sample_positions(width, histories.core.len());
    ui.set_core_sample_positions(ModelRc::new(VecModel::from(core_positions.clone())));
    let (line, area) = path_commands(&histories.core, &core_positions, 100.0);
    ui.set_core_line_commands(line.into());
    ui.set_core_area_commands(area.into());

    let temperature_positions = pantau::sample_positions(width, histories.temperatures.len());
    ui.set_temperature_sample_positions(ModelRc::new(VecModel::from(
        temperature_positions.clone(),
    )));
    let (line, area) = path_commands(&histories.temperatures, &temperature_positions, 100.0);
    ui.set_temperature_line_commands(line.into());
    ui.set_temperature_area_commands(area.into());

    let power_positions = pantau::sample_positions(width, histories.power.len());
    ui.set_power_sample_positions(ModelRc::new(VecModel::from(power_positions.clone())));
    let (line, area) = path_commands(&histories.power, &power_positions, 60.0);
    ui.set_power_line_commands(line.into());
    ui.set_power_area_commands(area.into());

    let memory_positions = pantau::sample_positions(width, histories.memory.len());
    ui.set_memory_sample_positions(ModelRc::new(VecModel::from(memory_positions.clone())));
    let (line, area) = path_commands(&histories.memory, &memory_positions, 100.0);
    ui.set_memory_line_commands(line.into());
    ui.set_memory_area_commands(area.into());
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    ui.window().set_size(LogicalSize::new(500.0, 188.0));
    let history = Rc::new(RefCell::new(ChartHistories::default()));
    ui.set_core_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_temperature_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_power_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_memory_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_core_reading("—".into());
    ui.set_temperature_reading("—".into());
    ui.set_power_reading("—".into());
    ui.set_memory_reading("—".into());
    ui.set_fan_reading("— RPM".into());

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
                (height + dy).max(180.0),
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

    let (weak_ui, chart_history) = (ui.as_weak(), history.clone());
    ui.on_chart_width_changed(move |width| {
        if let Some(ui) = weak_ui.upgrade() {
            set_chart_data(&ui, &chart_history.borrow(), width);
        }
    });

    #[cfg(windows)]
    ui.set_status("HKCU\\Software\\HWiNFO64\\VSB".into());
    #[cfg(not(windows))]
    ui.set_status("Data registry hanya tersedia di Windows".into());

    let weak_ui = ui.as_weak();
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_secs(2), move || {
        #[cfg(windows)]
        let readings = pantau::registry::read_vsb_values()
            .map(Some)
            .map_err(|error| error.to_string());
        #[cfg(not(windows))]
        let readings: Result<Option<std::collections::HashMap<String, f64>>, String> = Ok(None);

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

                    let width = ui.get_plot_viewbox_width();
                    set_chart_data(&ui, &histories, width);
                    ui.set_core_samples(ModelRc::new(VecModel::from(samples(&histories.core))));
                    ui.set_temperature_samples(ModelRc::new(VecModel::from(samples(
                        &histories.temperatures,
                    ))));
                    ui.set_power_samples(ModelRc::new(VecModel::from(samples(&histories.power))));
                    ui.set_memory_samples(ModelRc::new(VecModel::from(samples(&histories.memory))));
                }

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

                if core.is_some() {
                    #[cfg(windows)]
                    ui.set_status("HKCU\\Software\\HWiNFO64\\VSB".into());
                } else {
                    #[cfg(windows)]
                    ui.set_status("Sensor Core Usage (i3 6100) tidak ditemukan".into());
                }
            }
            Ok(None) => {
                ui.set_core_reading("—".into());
            }
            Err(error) => {
                ui.set_core_reading("—".into());
                ui.set_temperature_reading("—".into());
                ui.set_power_reading("—".into());
                ui.set_memory_reading("—".into());
                ui.set_fan_reading("— RPM".into());
                ui.set_status(format!("Gagal membaca registry: {error}").into());
            }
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
        assert_eq!(next_font_scale(2.0, 1), 2.0);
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
