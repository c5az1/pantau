#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use slint::{ComponentHandle, LogicalSize, ModelRc, PhysicalPosition, Timer, TimerMode, VecModel};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

slint::include_modules!();

fn window_size(ui: &MainWindow) -> (f32, f32) {
    let window = ui.window();
    let (scale, size) = (window.scale_factor(), window.size());
    (size.width as f32 / scale, size.height as f32 / scale)
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let history = Rc::new(RefCell::new(VecDeque::<f32>::new()));
    ui.set_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_sample_positions(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_reading("—".into());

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
                (width + dx).max(420.0),
                (height + dy).max(300.0),
            ));
        }
    });

    let (weak_ui, chart_history) = (ui.as_weak(), history.clone());
    ui.on_chart_width_changed(move |width| {
        if let Some(ui) = weak_ui.upgrade() {
            let history = chart_history.borrow();
            ui.set_sample_positions(ModelRc::new(VecModel::from(pantau::sample_positions(
                width,
                history.len(),
            ))));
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
        let reading = pantau::registry::read_vsb_values()
            .map(|values| values.get(pantau::CORE_USAGE_LABEL).copied())
            .map_err(|error| error.to_string());
        #[cfg(not(windows))]
        let reading: Result<Option<f64>, String> = Ok(None);

        let Some(ui) = weak_ui.upgrade() else {
            return;
        };

        match reading {
            Ok(Some(value)) => {
                let mut history = history.borrow_mut();
                history.push_back(value.clamp(0.0, 100.0) as f32);
                if history.len() > 60 {
                    history.pop_front();
                }

                ui.set_reading(format!("{value:.1} %").into());
                ui.set_samples(ModelRc::new(VecModel::from(
                    history.iter().copied().collect::<Vec<_>>(),
                )));
                ui.set_sample_positions(ModelRc::new(VecModel::from(pantau::sample_positions(
                    ui.get_plot_viewbox_width(),
                    history.len(),
                ))));
                #[cfg(windows)]
                ui.set_status("HKCU\\Software\\HWiNFO64\\VSB".into());
            }
            Ok(None) => {
                ui.set_reading("—".into());
                #[cfg(windows)]
                ui.set_status("Sensor Core Usage (i3 6100) tidak ditemukan".into());
            }
            Err(error) => {
                ui.set_reading("—".into());
                ui.set_status(format!("Gagal membaca registry: {error}").into());
            }
        }
    });

    ui.run()
}
