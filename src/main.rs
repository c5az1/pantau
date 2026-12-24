#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use slint::{ModelRc, Timer, TimerMode, VecModel};
use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let history = Rc::new(RefCell::new(VecDeque::<f32>::new()));
    ui.set_samples(ModelRc::new(VecModel::from(Vec::<f32>::new())));
    ui.set_reading("—".into());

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
