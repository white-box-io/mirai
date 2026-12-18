use std::sync::{Arc, Mutex};

use crate::{UpdateEvent, UpdateMode, check_now, restart_to_update, start};

#[test]
fn modes_parse_settings_values() {
    assert_eq!(UpdateMode::parse("auto"), Some(UpdateMode::Auto));
    assert_eq!(UpdateMode::parse(" notify "), Some(UpdateMode::Notify));
    assert_eq!(UpdateMode::parse("OFF"), Some(UpdateMode::Off));
    assert_eq!(UpdateMode::parse("daily"), None);
    assert_eq!("auto".parse::<UpdateMode>(), Ok(UpdateMode::Auto));
    assert!("daily".parse::<UpdateMode>().is_err());
}

#[test]
fn portable_exe_is_a_quiet_not_installed_no_op() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    start(UpdateMode::Auto, move |event| {
        sink.lock().unwrap().push(event)
    });
    check_now();
    restart_to_update();

    let events = seen.lock().unwrap().clone();
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| *event == UpdateEvent::NotInstalled));
    assert!(!events.contains(&UpdateEvent::UpToDate));
}
