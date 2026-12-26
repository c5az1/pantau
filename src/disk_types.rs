use crate::{match_disk_type, DiskTypeDescriptor};

pub struct WindowsDiskTypeDetector {
    devices: Vec<DiskTypeDescriptor>,
}

impl WindowsDiskTypeDetector {
    pub fn new() -> Self {
        Self {
            devices: read_physical_disk_descriptors(),
        }
    }

    pub fn refresh(&mut self, names: &[String]) -> Vec<Option<String>> {
        self.devices = read_physical_disk_descriptors();
        names
            .iter()
            .map(|name| match_disk_type(name, &self.devices).map(str::to_owned))
            .collect()
    }
}

#[cfg(windows)]
fn read_physical_disk_descriptors() -> Vec<DiskTypeDescriptor> {
    use std::{ffi::c_void, mem::size_of, ptr::null};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            Ioctl::{
                PropertyStandardQuery, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
                DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY,
                STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY,
            },
            IO::DeviceIoControl,
        },
    };

    let mut devices = Vec::new();
    for drive_number in 0..256 {
        let path: Vec<u16> = format!(r"\\.\PhysicalDrive{drive_number}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }

        let descriptor_query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut descriptor_buffer = vec![0u64; 512];
        let mut descriptor_bytes = 0u32;
        let descriptor_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                &descriptor_query as *const _ as *const c_void,
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                descriptor_buffer.as_mut_ptr() as *mut c_void,
                size_of_val_bytes(&descriptor_buffer),
                &mut descriptor_bytes,
                null_mut(),
            ) != 0
        };

        let seek_query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceSeekPenaltyProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut seek_descriptor = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        let mut seek_bytes = 0u32;
        let seek_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                &seek_query as *const _ as *const c_void,
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                &mut seek_descriptor as *mut _ as *mut c_void,
                size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                &mut seek_bytes,
                null_mut(),
            ) != 0
                && seek_bytes >= size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32
        };

        if descriptor_ok && descriptor_bytes >= size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32 {
            let descriptor =
                unsafe { &*(descriptor_buffer.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
            if let Some(model) =
                descriptor_product_id(&descriptor_buffer, descriptor, descriptor_bytes)
            {
                devices.push(DiskTypeDescriptor {
                    model,
                    bus_type: Some(descriptor.BusType),
                    incurs_seek_penalty: seek_ok.then_some(seek_descriptor.IncursSeekPenalty),
                });
            }
        }

        unsafe {
            CloseHandle(handle);
        }
    }
    devices
}

#[cfg(not(windows))]
fn read_physical_disk_descriptors() -> Vec<DiskTypeDescriptor> {
    Vec::new()
}

#[cfg(windows)]
fn size_of_val_bytes(buffer: &[u64]) -> u32 {
    (buffer.len() * std::mem::size_of::<u64>()) as u32
}

#[cfg(windows)]
fn descriptor_product_id(
    buffer: &[u64],
    descriptor: &windows_sys::Win32::System::Ioctl::STORAGE_DEVICE_DESCRIPTOR,
    returned_bytes: u32,
) -> Option<String> {
    let offset = descriptor.ProductIdOffset as usize;
    let returned_bytes = returned_bytes as usize;
    let buffer = unsafe {
        std::slice::from_raw_parts(
            buffer.as_ptr() as *const u8,
            buffer.len() * std::mem::size_of::<u64>(),
        )
    };
    let buffer = &buffer[..returned_bytes.min(buffer.len())];
    if offset == 0 || offset >= buffer.len() {
        return None;
    }
    let product_id = &buffer[offset..];
    let length = product_id.iter().position(|byte| *byte == 0)?;
    let model = String::from_utf8_lossy(&product_id[..length])
        .trim()
        .to_owned();
    (!model.is_empty()).then_some(model)
}

#[cfg(windows)]
use std::ptr::null_mut;
