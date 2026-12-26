use crate::disk_activity_from_idle;
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Storage::FileSystem::GetLogicalDrives,
    System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
        PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_NO_INSTANCE, PDH_CSTATUS_NO_OBJECT,
        PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
        PDH_INVALID_DATA, PDH_INVALID_INSTANCE, PDH_INVALID_PATH, PDH_NO_DATA,
    },
};

pub struct DiskActivityMonitor {
    query: PDH_HQUERY,
    drive_mask: u32,
    counters: Vec<(char, Option<PDH_HCOUNTER>)>,
}

impl DiskActivityMonitor {
    pub fn new() -> Result<Self, String> {
        let drive_mask = logical_drive_mask()?;
        let (query, counters) = open_counters(drive_mask)?;
        Ok(Self {
            query,
            drive_mask,
            counters,
        })
    }

    pub fn read_activity(&mut self) -> Result<Vec<(char, Option<f64>)>, String> {
        let drive_mask = logical_drive_mask()?;
        if drive_mask != self.drive_mask {
            let (query, counters) = open_counters(drive_mask)?;
            unsafe {
                PdhCloseQuery(self.query);
            }
            self.query = query;
            self.drive_mask = drive_mask;
            self.counters = counters;
        }

        if self.counters.is_empty() {
            return Ok(Vec::new());
        }

        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != 0 && !is_unavailable_status(status) {
            return Err(format!("PdhCollectQueryData gagal (0x{status:08X})"));
        }

        self.counters
            .iter()
            .map(|(letter, counter)| {
                let Some(counter) = counter else {
                    return Ok((*letter, None));
                };
                if status != 0 {
                    return Ok((*letter, None));
                }

                let mut value = PDH_FMT_COUNTERVALUE::default();
                let status = unsafe {
                    PdhGetFormattedCounterValue(*counter, PDH_FMT_DOUBLE, null_mut(), &mut value)
                };
                if status != 0 {
                    if is_unavailable_status(status) {
                        return Ok((*letter, None));
                    }
                    return Err(format!(
                        "PdhGetFormattedCounterValue untuk {letter}: gagal (0x{status:08X})"
                    ));
                }
                if value.CStatus != PDH_CSTATUS_VALID_DATA && value.CStatus != PDH_CSTATUS_NEW_DATA
                {
                    if is_unavailable_status(value.CStatus) {
                        return Ok((*letter, None));
                    }
                    return Err(format!(
                        "Counter LogicalDisk({letter}:) tidak valid (0x{:08X})",
                        value.CStatus
                    ));
                }

                Ok((
                    *letter,
                    disk_activity_from_idle(unsafe { value.Anonymous.doubleValue }),
                ))
            })
            .collect()
    }
}

impl Drop for DiskActivityMonitor {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

fn logical_drive_mask() -> Result<u32, String> {
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        Err(format!(
            "GetLogicalDrives gagal: {}",
            io::Error::last_os_error()
        ))
    } else {
        Ok(mask)
    }
}

fn open_counters(
    drive_mask: u32,
) -> Result<(PDH_HQUERY, Vec<(char, Option<PDH_HCOUNTER>)>), String> {
    let mut query = null_mut();
    let status = unsafe { PdhOpenQueryW(null(), 0, &mut query) };
    if status != 0 {
        return Err(format!("PdhOpenQueryW gagal (0x{status:08X})"));
    }

    let mut counters = Vec::new();
    for (index, letter) in ('A'..='Z').enumerate() {
        if drive_mask & (1 << index) == 0 {
            continue;
        }
        let path: Vec<u16> = format!("\\LogicalDisk({letter}:)\\% Idle Time")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut counter = null_mut();
        let status = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
        if status == 0 {
            counters.push((letter, Some(counter)));
        } else if is_unavailable_status(status) {
            counters.push((letter, None));
        } else {
            unsafe {
                PdhCloseQuery(query);
            }
            return Err(format!(
                "PdhAddEnglishCounterW untuk {letter}: gagal (0x{status:08X})"
            ));
        }
    }

    Ok((query, counters))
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
