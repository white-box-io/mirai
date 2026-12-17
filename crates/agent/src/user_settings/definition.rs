//! One setting: its dotted key (like VS Code's "editor.fontSize"), how it reads from and writes to `Preferences`,
//! and what its default is. The default is whatever an empty `Preferences` reads as.

use serde_json::Value;

use crate::store::Preferences;

/// How a setting reads and writes, as the plain value the user sees (a switch is on or off, not "..._off").
#[derive(Clone, Copy)]
pub enum Access {
    Switch(fn(&Preferences) -> bool, fn(&mut Preferences, bool)),
    Number(fn(&Preferences) -> f64, fn(&mut Preferences, f64)),
    Text(fn(&Preferences) -> String, fn(&mut Preferences, String)),
    List(fn(&Preferences) -> Vec<String>, fn(&mut Preferences, Vec<String>)),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NumberRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Clone, Copy)]
pub struct SettingDef {
    pub key: &'static str,
    pub access: Access,
    /// Allowed values of a text setting shown as a dropdown or segmented choice; empty = free text.
    pub options: &'static [&'static str],
    pub range: Option<NumberRange>,
}

pub fn switch_def(key: &'static str, read: fn(&Preferences) -> bool, write: fn(&mut Preferences, bool)) -> SettingDef {
    SettingDef { key, access: Access::Switch(read, write), options: &[], range: None }
}

pub fn number_def(key: &'static str, range: NumberRange, read: fn(&Preferences) -> f64, write: fn(&mut Preferences, f64)) -> SettingDef {
    SettingDef { key, access: Access::Number(read, write), options: &[], range: Some(range) }
}

pub fn choice_def(key: &'static str, options: &'static [&'static str], read: fn(&Preferences) -> String, write: fn(&mut Preferences, String)) -> SettingDef {
    SettingDef { key, access: Access::Text(read, write), options, range: None }
}

pub fn text_def(key: &'static str, read: fn(&Preferences) -> String, write: fn(&mut Preferences, String)) -> SettingDef {
    SettingDef { key, access: Access::Text(read, write), options: &[], range: None }
}

pub fn list_def(key: &'static str, read: fn(&Preferences) -> Vec<String>, write: fn(&mut Preferences, Vec<String>)) -> SettingDef {
    SettingDef { key, access: Access::List(read, write), options: &[], range: None }
}

/// 14 stays `14`, 1.5 stays `1.5`: whole numbers are written without a decimal point.
pub fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 1e15 { Value::from(number as i64) } else { Value::from(number) }
}

impl SettingDef {
    pub fn read(&self, preferences: &Preferences) -> Value {
        match self.access {
            Access::Switch(read, _) => Value::Bool(read(preferences)),
            Access::Number(read, _) => number_value(read(preferences)),
            Access::Text(read, _) => Value::String(read(preferences)),
            Access::List(read, _) => Value::from(read(preferences)),
        }
    }

    /// Writes `value` into `preferences`. False when the value has the wrong type or is out of range, and nothing changes.
    pub fn write(&self, preferences: &mut Preferences, value: &Value) -> bool {
        match self.access {
            Access::Switch(_, write) => value.as_bool().map(|on| write(preferences, on)).is_some(),
            Access::Number(_, write) => match value.as_f64().filter(|number| self.in_range(*number)) {
                Some(number) => {
                    write(preferences, number);
                    true
                }
                None => false,
            },
            Access::Text(_, write) => match value.as_str().filter(|text| self.options.is_empty() || self.options.contains(text)) {
                Some(text) => {
                    write(preferences, text.to_string());
                    true
                }
                None => false,
            },
            Access::List(_, write) => match string_list(value) {
                Some(items) => {
                    write(preferences, items);
                    true
                }
                None => false,
            },
        }
    }

    fn in_range(&self, number: f64) -> bool {
        self.range.is_none_or(|range| number >= range.min && number <= range.max)
    }

    pub fn default_value(&self) -> Value {
        self.read(&Preferences::default())
    }

    pub fn is_changed(&self, preferences: &Preferences) -> bool {
        self.read(preferences) != self.default_value()
    }

    pub fn reset(&self, preferences: &mut Preferences) {
        self.write(preferences, &self.default_value());
    }
}

fn string_list(value: &Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|item| item.as_str().map(String::from)).collect()
}
