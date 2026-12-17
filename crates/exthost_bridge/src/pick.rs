pub const PRETTIER_ID: &str = "esbenp.prettier-vscode";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatter {
    pub extension_id: String,
    pub display_name: String,
    pub handle: u64,
}

/// User setting first (matches extension id or display name), then Prettier, then the first one.
pub fn pick_formatter<'a>(
    formatters: &'a [Formatter],
    user_setting: Option<&str>,
) -> Option<&'a Formatter> {
    let wanted = user_setting.map(str::trim).filter(|name| !name.is_empty());
    let from_setting = wanted.and_then(|name| {
        formatters.iter().find(|formatter| {
            formatter.extension_id.eq_ignore_ascii_case(name) || formatter.display_name == name
        })
    });
    from_setting
        .or_else(|| {
            formatters
                .iter()
                .find(|formatter| formatter.extension_id.eq_ignore_ascii_case(PRETTIER_ID))
        })
        .or_else(|| formatters.first())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formatter(extension_id: &str, handle: u64) -> Formatter {
        Formatter {
            extension_id: extension_id.into(),
            display_name: format!("name-{extension_id}"),
            handle,
        }
    }

    fn list() -> Vec<Formatter> {
        vec![formatter("a.first", 1), formatter(PRETTIER_ID, 2), formatter("b.other", 3)]
    }

    #[test]
    fn user_setting_wins() {
        assert_eq!(pick_formatter(&list(), Some("b.other")).unwrap().handle, 3);
    }

    #[test]
    fn prettier_beats_first() {
        assert_eq!(pick_formatter(&list(), None).unwrap().handle, 2);
    }

    #[test]
    fn unknown_setting_falls_back() {
        assert_eq!(pick_formatter(&list(), Some("nope")).unwrap().handle, 2);
    }

    #[test]
    fn first_when_no_prettier() {
        let only = vec![formatter("a.first", 1), formatter("b.other", 3)];
        assert_eq!(pick_formatter(&only, Some("")).unwrap().handle, 1);
    }

    #[test]
    fn empty_list_gives_none() {
        assert!(pick_formatter(&[], None).is_none());
    }
}
