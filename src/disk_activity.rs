use crate::disk_activity_from_idle;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_NO_INSTANCE, PDH_CSTATUS_NO_OBJECT,
    PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_INVALID_DATA, PDH_INVALID_INSTANCE, PDH_INVALID_PATH, PDH_NO_DATA,
};

const DRIVE_LETTERS: [char; 7] = ['C', 'D', 'E', 'F', 'G', 'H', 'I'];

pub struct DiskActivityMonitor {
    query: PDH_HQUERY,
    counters: [Option<PDH_HCOUNTER>; 7],
}

impl DiskActivityMonitor {
    pub fn new() -> Result<Self, String> {
        let mut query = null_mut();
        let status = unsafe { PdhOpenQueryW(null(), 0, &mut query) };
        if status != 0 {
            return Err(format!("PdhOpenQueryW gagal (0x{status:08X})"));
        }

        let mut counters = [None; DRIVE_LETTERS.len()];
        for (index, letter) in DRIVE_LETTERS.iter().enumerate() {
            let path: Vec<u16> = format!("\\LogicalDisk({letter}:)\\% Idle Time")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut counter = null_mut();
            let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
            if status == 0 {
                counters[index] = Some(counter);
            } else if !is_unavailable_status(status) {
                unsafe {
                    PdhCloseQuery(query);
                }
                return Err(format!(
                    "PdhAddEnglishCounterW untuk {letter}: gagal (0x{status:08X})"
                ));
            }
        }

        Ok(Self { query, counters })
    }

    pub fn read_activity(&mut self) -> Result<[Option<f64>; 7], String> {
        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != 0 && !is_unavailable_status(status) {
            return Err(format!("PdhCollectQueryData gagal (0x{status:08X})"));
        }
        if status != 0 {
            return Ok([None; DRIVE_LETTERS.len()]);
        }

        let mut readings = [None; DRIVE_LETTERS.len()];
        for (index, counter) in self.counters.iter().enumerate() {
            let Some(counter) = counter else {
                continue;
            };

            let mut value = PDH_FMT_COUNTERVALUE::default();
            let status = unsafe {
                PdhGetFormattedCounterValue(*counter, PDH_FMT_DOUBLE, null_mut(), &mut value)
            };
            if status != 0 {
                if is_unavailable_status(status) {
                    continue;
                }
                return Err(format!(
                    "PdhGetFormattedCounterValue untuk {}: gagal (0x{status:08X})",
                    DRIVE_LETTERS[index]
                ));
            }
            if value.CStatus != PDH_CSTATUS_VALID_DATA && value.CStatus != PDH_CSTATUS_NEW_DATA {
                if is_unavailable_status(value.CStatus) {
                    continue;
                }
                return Err(format!(
                    "Counter LogicalDisk({}:) tidak valid (0x{:08X})",
                    DRIVE_LETTERS[index], value.CStatus
                ));
            }

            readings[index] = disk_activity_from_idle(unsafe { value.Anonymous.doubleValue });
        }

        Ok(readings)
    }
}

impl Drop for DiskActivityMonitor {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

fn is_unavailable_status(status: u32) -> bool {
    matches!(
        status,
        PDH_CSTATUS_NO_INSTANCE
            | PDH_CSTATUS_NO_OBJECT
            | PDH_INVALID_DATA
            | PDH_INVALID_INSTANCE
            | PDH_INVALID_PATH
            | PDH_NO_DATA
    )
}
