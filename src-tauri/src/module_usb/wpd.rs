//! Vendor PTP transfers through the stock Windows Portable Devices driver.
use anyhow::{Context, Result, bail, ensure};
use std::{ptr, sync::Mutex};
use windows::{
    Win32::{
        Devices::PortableDevices::*,
        Foundation::PROPERTYKEY,
        System::{Com::StructuredStorage::PROPVARIANT, Com::*, Variant::VT_UI4},
    },
    core::{HSTRING, PWSTR},
};

pub const NO_CAMERA: &str = "Expected one Z 7II connected to Windows in MTP/PTP mode.";
pub const UNSUPPORTED: &str = "The camera does not support this USB command.";

static USB: Mutex<()> = Mutex::new(());

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

// One blocking task owns the device through transfer, restart and verification.
pub fn run<T>(operation: impl FnOnce() -> Result<T>) -> Result<T, String> {
    let _lock = USB
        .lock()
        .map_err(|_| "USB 任务中断，请重新打开 ztools。")?;
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.map_err(|e| e.to_string())?;
    let _apartment = Apartment;
    operation().map_err(|e| format!("{e:#}"))
}

fn device_id() -> Result<String> {
    unsafe {
        let manager: IPortableDeviceManager =
            CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
        let mut count = 0;
        manager.GetDevices(ptr::null_mut(), &mut count)?;
        ensure!(count != 0, NO_CAMERA);
        let mut ids = vec![PWSTR::null(); count as usize];
        let result = manager.GetDevices(ids.as_mut_ptr(), &mut count);
        let mut matches = Vec::new();
        for id in ids {
            if !id.is_null() {
                let name = id.to_string();
                CoTaskMemFree(Some(id.0.cast()));
                if let Ok(name) = name
                    && name.to_ascii_lowercase().contains("vid_04b0&pid_044b")
                {
                    matches.push(name);
                }
            }
        }
        result?;
        ensure!(matches.len() == 1, NO_CAMERA);
        Ok(matches.remove(0))
    }
}

fn values() -> windows::core::Result<IPortableDeviceValues> {
    unsafe { CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER) }
}

pub struct Camera {
    pub id: String,
    device: IPortableDevice,
    pub synchronized: bool,
}

impl Drop for Camera {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.Close();
        }
    }
}

impl Camera {
    pub fn open() -> Result<Self> {
        let id = device_id()?;
        unsafe {
            let device: IPortableDevice =
                CoCreateInstance(&PortableDevice, None, CLSCTX_INPROC_SERVER)?;
            device
                .Open(&HSTRING::from(&id), &values()?)
                .context("Windows MTP device is not ready")?;
            Ok(Self {
                id,
                device,
                synchronized: true,
            })
        }
    }

    fn command(
        &self,
        key: PROPERTYKEY,
        fields: IPortableDeviceValues,
    ) -> Result<IPortableDeviceValues> {
        unsafe {
            fields.SetGuidValue(&WPD_PROPERTY_COMMON_COMMAND_CATEGORY, &key.fmtid)?;
            fields.SetUnsignedIntegerValue(&WPD_PROPERTY_COMMON_COMMAND_ID, key.pid)?;
            let result = self.device.SendCommand(0, &fields)?;
            result.GetErrorValue(&WPD_PROPERTY_COMMON_HRESULT)?.ok()?;
            Ok(result)
        }
    }

    pub fn read(&mut self, opcode: u32, args: &[u32]) -> Result<Vec<u8>> {
        self.request(opcode, args, None)
    }

    pub fn put(&mut self, args: &[u32], bytes: &[u8]) -> Result<()> {
        self.request(0x94e5, args, Some(bytes))?;
        Ok(())
    }

    fn request(&mut self, opcode: u32, args: &[u32], output: Option<&[u8]>) -> Result<Vec<u8>> {
        ensure!(self.synchronized, "Windows MTP session interrupted.");
        ensure!(args.len() <= 5, "Invalid PTP arguments.");
        unsafe {
            let params: IPortableDevicePropVariantCollection = CoCreateInstance(
                &PortableDevicePropVariantCollection,
                None,
                CLSCTX_INPROC_SERVER,
            )?;
            for &arg in args {
                let mut value = PROPVARIANT::default();
                let inner = &mut *value.Anonymous.Anonymous;
                inner.vt = VT_UI4;
                inner.Anonymous.ulVal = arg;
                params.Add(&value)?;
            }
            let fields = values()?;
            fields.SetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_OPERATION_CODE, opcode)?;
            fields.SetIUnknownValue(&WPD_PROPERTY_MTP_EXT_OPERATION_PARAMS, &params)?;
            let command = if let Some(bytes) = output {
                fields.SetUnsignedLargeIntegerValue(
                    &WPD_PROPERTY_MTP_EXT_TRANSFER_TOTAL_DATA_SIZE,
                    bytes.len() as u64,
                )?;
                WPD_COMMAND_MTP_EXT_EXECUTE_COMMAND_WITH_DATA_TO_WRITE
            } else {
                WPD_COMMAND_MTP_EXT_EXECUTE_COMMAND_WITH_DATA_TO_READ
            };
            self.synchronized = false;
            let start = self.command(command, fields)?;
            let raw = start.GetStringValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_CONTEXT)?;
            ensure!(!raw.is_null(), "Missing MTP transfer context.");
            let context = HSTRING::from_wide(raw.as_wide());
            CoTaskMemFree(Some(raw.0.cast()));
            let data = match output {
                Some(bytes) => self.write_data(&start, &context, bytes),
                None => self.read_data(&start, &context),
            };
            // Even failed transfers must end before a cancellation or legacy fallback.
            let ended = self.command(WPD_COMMAND_MTP_EXT_END_DATA_TRANSFER, transfer(&context)?)?;
            self.synchronized = true;
            let data = data?;
            let response = ended.GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_RESPONSE_CODE)?;
            match response {
                0x2001 => Ok(data),
                0x2005 | 0x201d => bail!(UNSUPPORTED),
                0x2019 => bail!("The camera is busy. Check its status before retrying."),
                _ => bail!("PTP 0x{opcode:04X} returned 0x{response:04X}."),
            }
        }
    }

    fn read_data(&self, start: &IPortableDeviceValues, context: &HSTRING) -> Result<Vec<u8>> {
        unsafe {
            let size = start
                .GetUnsignedLargeIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_TOTAL_DATA_SIZE)?;
            ensure!(size != 0, UNSUPPORTED);
            ensure!(size <= 100_000, "Unexpected MTP reply size {size}.");
            let fields = transfer(context)?;
            fields.SetUnsignedIntegerValue(
                &WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_TO_READ,
                size as u32,
            )?;
            let mut data = vec![0; size as usize];
            fields.SetBufferValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_DATA, &data)?;
            let result = self.command(WPD_COMMAND_MTP_EXT_READ_DATA, fields)?;
            let count =
                result.GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_READ)?;
            ensure!(
                u64::from(count) == size,
                "Incomplete MTP reply {count}/{size}."
            );
            let mut buffer = ptr::null_mut();
            let mut capacity = 0;
            result.GetBufferValue(
                &WPD_PROPERTY_MTP_EXT_TRANSFER_DATA,
                &mut buffer,
                &mut capacity,
            )?;
            let valid = !buffer.is_null() && capacity >= count;
            if valid {
                data.copy_from_slice(std::slice::from_raw_parts(buffer, count as usize));
            }
            CoTaskMemFree(Some(buffer.cast()));
            ensure!(valid, "Incomplete MTP data buffer.");
            Ok(data)
        }
    }

    fn write_data(
        &self,
        start: &IPortableDeviceValues,
        context: &HSTRING,
        bytes: &[u8],
    ) -> Result<Vec<u8>> {
        unsafe {
            let limit = start
                .GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_OPTIMAL_TRANSFER_BUFFER_SIZE)?;
            ensure!(limit > 0, "Windows returned an empty MTP write capacity.");
            for part in bytes.chunks(limit as usize) {
                let fields = transfer(context)?;
                fields.SetUnsignedIntegerValue(
                    &WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_TO_WRITE,
                    part.len() as u32,
                )?;
                fields.SetBufferValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_DATA, part)?;
                let result = self.command(WPD_COMMAND_MTP_EXT_WRITE_DATA, fields)?;
                let written = result
                    .GetUnsignedIntegerValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_NUM_BYTES_WRITTEN)?;
                ensure!(written as usize == part.len(), "Incomplete MTP write.");
            }
            Ok(Vec::new())
        }
    }
}

fn transfer(context: &HSTRING) -> Result<IPortableDeviceValues> {
    let fields = values()?;
    unsafe {
        fields.SetStringValue(&WPD_PROPERTY_MTP_EXT_TRANSFER_CONTEXT, context)?;
    }
    Ok(fields)
}
