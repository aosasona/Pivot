//! Per-user Windows startup registration for Pivot.

use std::os::windows::ffi::OsStrExt;
use windows::{
    Win32::System::Registry::{
        HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
        RegSetValueExW,
    },
    core::PCWSTR,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Pivot";

pub fn set_start_on_boot(enabled: bool) -> Result<(), String> {
    let mut key = Default::default();
    let key_name = wide(RUN_KEY);
    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_name.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
        .ok()
        .map_err(|error| format!("Could not open the Windows startup registry key: {error}"))?;
    }

    let value_name = wide(VALUE_NAME);
    let result = if enabled {
        let executable = std::env::current_exe()
            .map_err(|error| format!("Could not locate Pivot.exe: {error}"))?;
        let command = format!("\"{}\"", executable.display());
        let bytes = wide(&command)
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        unsafe {
            RegSetValueExW(key, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(&bytes))
                .ok()
                .map_err(|error| format!("Could not enable Pivot at Windows sign-in: {error}"))
        }
    } else {
        unsafe {
            let result = RegDeleteValueW(key, PCWSTR(value_name.as_ptr()));
            // Missing is already the desired disabled state.
            if result.0 == 2 {
                Ok(())
            } else {
                result
                    .ok()
                    .map_err(|error| format!("Could not disable Pivot at Windows sign-in: {error}"))
            }
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

fn wide(value: &str) -> Vec<u16> {
    std::ffi::OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}
