//! Settings → Voice: microphone and speaker pickers. The device list is read when the dropdown opens.

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;
use voice::VoiceConfig;

use crate::settings_kit::CONTROL_HEIGHT;
use crate::settings_view::setting_row;
use crate::MiraiWindow;

const SYSTEM_DEFAULT: &str = "System default";

fn device_picker(
    id: &'static str,
    chosen: Option<String>,
    list_names: fn() -> Vec<String>,
    save_choice: fn(&mut VoiceConfig, Option<String>),
    view: Entity<MiraiWindow>,
) -> impl IntoElement {
    let label = chosen.clone().unwrap_or_else(|| SYSTEM_DEFAULT.to_string());
    Button::new(id).outline().h(CONTROL_HEIGHT).label(label).dropdown_menu(move |menu, _, _| {
        let names = list_names();
        let default_item = device_item(SYSTEM_DEFAULT.to_string(), None, chosen.is_none(), save_choice, &view);
        let menu = menu.item(default_item);
        names.into_iter().fold(menu, |menu, name| {
            let is_chosen = chosen.as_deref() == Some(name.as_str());
            menu.item(device_item(name.clone(), Some(name), is_chosen, save_choice, &view))
        })
    })
}

fn device_item(label: String, choice: Option<String>, is_chosen: bool, save_choice: fn(&mut VoiceConfig, Option<String>), view: &Entity<MiraiWindow>) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).checked(is_chosen).on_click(move |_, _, cx| {
        let mut config = voice::load();
        save_choice(&mut config, choice.clone());
        voice::save(&config);
        view.update(cx, |_, cx| cx.notify());
    })
}

impl MiraiWindow {
    pub(crate) fn device_rows(&mut self, config: &VoiceConfig, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = cx.entity();
        let microphone = device_picker("voice-input-device", config.input_device.clone(), voice::input_device_names, |config, name| config.input_device = name, view.clone());
        let speaker = device_picker("voice-output-device", config.output_device.clone(), voice::output_device_names, |config, name| config.output_device = name, view);
        vec![
            setting_row("Microphone", "Used for dictation. A missing device falls back to the system default.", microphone, cx),
            setting_row("Speaker", "Used for read-aloud and Mirai sounds. Mirai sounds switch after a restart.", speaker, cx),
        ]
    }
}
