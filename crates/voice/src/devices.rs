//! Microphone and speaker choice. A saved name that is no longer plugged in falls back to the system default.

use cpal::Device;
use cpal::traits::{DeviceTrait as _, HostTrait as _};

pub fn input_device_names() -> Vec<String> {
    cpal::default_host().input_devices().map(|devices| devices.filter_map(|device| device.name().ok()).collect()).unwrap_or_default()
}

pub fn output_device_names() -> Vec<String> {
    cpal::default_host().output_devices().map(|devices| devices.filter_map(|device| device.name().ok()).collect()).unwrap_or_default()
}

/// The saved name when it is in the list, otherwise None (system default).
pub(crate) fn name_to_use<'a>(saved: Option<&'a str>, available: &[String]) -> Option<&'a str> {
    saved.filter(|name| available.iter().any(|available_name| available_name == name))
}

pub fn find_input(saved: Option<&str>) -> Option<Device> {
    let host = cpal::default_host();
    let named = name_to_use(saved, &input_device_names()).and_then(|name| host.input_devices().ok()?.find(|device| device.name().is_ok_and(|found| found == name)));
    named.or_else(|| host.default_input_device())
}

pub fn find_output(saved: Option<&str>) -> Option<Device> {
    let host = cpal::default_host();
    let named = name_to_use(saved, &output_device_names()).and_then(|name| host.output_devices().ok()?.find(|device| device.name().is_ok_and(|found| found == name)));
    named.or_else(|| host.default_output_device())
}

/// Opens the chosen speaker (or the default) for playing sound.
pub fn open_output_stream() -> anyhow::Result<(rodio::OutputStream, rodio::OutputStreamHandle)> {
    let saved = crate::config::load().output_device;
    match find_output(saved.as_deref()) {
        Some(device) => Ok(rodio::OutputStream::try_from_device(&device)?),
        None => Ok(rodio::OutputStream::try_default()?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        vec!["Headset".to_string(), "Speakers".to_string()]
    }

    #[::core::prelude::v1::test]
    fn saved_name_in_list_is_used() {
        assert_eq!(name_to_use(Some("Headset"), &names()), Some("Headset"));
    }

    #[::core::prelude::v1::test]
    fn missing_name_falls_back_to_default() {
        assert_eq!(name_to_use(Some("Unplugged"), &names()), None);
        assert_eq!(name_to_use(None, &names()), None);
    }
}
