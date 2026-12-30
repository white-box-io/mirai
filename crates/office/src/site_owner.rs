//! Who uploaded files belong to: the owner of the project's remote root.
//! A root copied up from Windows can belong to a user id the server does not know. Copying that owner spreads it to
//! every upload, and cPanel/FTP can no longer edit the files. Then the nearest parent folder with a real owner counts.

use crate::remote::shell_quote;

/// Shell script: gives `remote_paths` the site's owner, and fails when the first of them did not get it.
pub fn chown_script(remote_root: &str, remote_paths: &[String]) -> String {
    let root = shell_quote(remote_root);
    let quoted: Vec<String> = remote_paths.iter().map(|path| shell_quote(path)).collect();
    let first = quoted.first().cloned().unwrap_or_default();
    let all = quoted.join(" ");
    format!(
        r#"root={root}; folder=$root
while [ "$(stat -c %U "$folder")" = UNKNOWN ] && [ "$folder" != / ]; do folder=$(dirname "$folder"); done
owner=$(stat -c %U "$folder"); group=$(stat -c %G "$folder")
if [ "$folder" != "$root" ] && [ "$owner" = root ]; then echo "no real owner found for $root" >&2; exit 1; fi
if [ "$folder" != "$root" ] || [ "$group" = UNKNOWN ]; then group=$(id -gn "$owner"); fi
chown "$owner:$group" {all}
[ "$(stat -c %U {first})" = "$owner" ]"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_quotes_every_path() {
        let script = chown_script("/home/a b", &["/home/a b/it's.php".into(), "/home/a b/new".into()]);
        assert!(script.starts_with("root='/home/a b'; "));
        assert!(script.contains(r#"chown "$owner:$group" '/home/a b/it'\''s.php' '/home/a b/new'"#));
        assert!(script.ends_with(r#"[ "$(stat -c %U '/home/a b/it'\''s.php')" = "$owner" ]"#));
    }
}
