//! Shows the page at a phone's size through the DevTools protocol (like DevTools' device toolbar).

use serde_json::json;

use crate::browser_engine::BrowserEngine;

pub(crate) const IPHONE_WIDTH: u32 = 393;
pub(crate) const IPHONE_HEIGHT: u32 = 852;
const IPHONE_SCALE: u32 = 2;
const IPHONE_USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";

pub(crate) enum Device {
    Desktop,
    Iphone,
}

pub(crate) fn parse(name: &str) -> Option<Device> {
    match name.to_lowercase().as_str() {
        "desktop" | "off" | "none" => Some(Device::Desktop),
        "iphone" | "phone" | "mobile" => Some(Device::Iphone),
        _ => None,
    }
}

/// Switches the page, then reloads it so the site sees the new user agent.
pub(crate) fn apply(engine: &BrowserEngine, device: &Device) {
    match device {
        Device::Iphone => {
            let metrics = json!({ "width": IPHONE_WIDTH, "height": IPHONE_HEIGHT, "deviceScaleFactor": IPHONE_SCALE, "mobile": true });
            engine.devtools_call("Emulation.setDeviceMetricsOverride", metrics, |_| {});
            engine.devtools_call("Emulation.setTouchEmulationEnabled", json!({ "enabled": true, "maxTouchPoints": 5 }), |_| {});
            engine.devtools_call("Emulation.setUserAgentOverride", json!({ "userAgent": IPHONE_USER_AGENT }), |_| {});
        }
        Device::Desktop => {
            engine.devtools_call("Emulation.clearDeviceMetricsOverride", json!({}), |_| {});
            engine.devtools_call("Emulation.setTouchEmulationEnabled", json!({ "enabled": false }), |_| {});
            engine.devtools_call("Emulation.setUserAgentOverride", json!({ "userAgent": "" }), |_| {});
        }
    }
    engine.reload();
}
