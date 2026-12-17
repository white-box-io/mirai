//! `mirai install`: copies this exe to %LOCALAPPDATA%\Programs\Mirai, adds a Start menu shortcut, and moves Zed's
//! Kaggle-agent entry to the installed path. `mirai uninstall` removes the copy, the shortcut and auto-start
//! (your ~/.mirai data stays). Auto-start itself is a switch in Settings → Look.

use anyhow::{Context, Result};
use std::path::PathBuf;

fn install_folder() -> PathBuf {
    agent::autostart::install_folder()
}

fn start_menu_shortcut() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Mirai.lnk")
}

/// Copies mirai.exe and mirai-cli.exe from the folder this program runs from.
pub fn install() -> Result<()> {
    let build_folder = std::env::current_exe()?.parent().context("program folder")?.to_path_buf();
    let source = build_folder.join("mirai.exe");
    anyhow::ensure!(source.exists(), "mirai.exe not found next to {}", std::env::current_exe()?.display());
    let folder = install_folder();
    std::fs::create_dir_all(&folder)?;
    let target = folder.join("mirai.exe");
    if build_folder != folder {
        for program in ["mirai.exe", "mirai-cli.exe", "mirai-compress.exe"] {
            let from = build_folder.join(program);
            if from.exists() {
                std::fs::copy(&from, folder.join(program)).with_context(|| format!("copy {program} (close Mirai first if it is running from {})", folder.display()))?;
            }
        }
    }
    make_shortcut(&target)?;
    let added_to_path = set_on_user_path(&folder, true)?;
    let moved = move_zed_entry(&source, &target)?;
    println!("installed {}", target.display());
    println!("Start menu: Mirai");
    if added_to_path {
        println!("added {} to your PATH: open a new terminal, then `mirai .` opens that folder", folder.display());
    }
    if moved {
        println!("Zed's Mirai entries now point at the installed copy");
    }
    Ok(())
}

pub fn uninstall() -> Result<()> {
    agent::autostart::set(false)?;
    let _ = std::fs::remove_file(start_menu_shortcut());
    let _ = set_on_user_path(&install_folder(), false);
    let target = install_folder().join("mirai.exe");
    if target.exists() && std::env::current_exe()? != target {
        std::fs::remove_file(&target)?;
    }
    println!("removed the installed copy, shortcut and auto-start; ~/.mirai is kept");
    Ok(())
}

/// A .lnk through Windows' own shell object (no extra crate).
fn make_shortcut(target: &std::path::Path) -> Result<()> {
    let shortcut = start_menu_shortcut();
    let quoted = |text: String| text.replace('\'', "''");
    let script = format!(
        "$shell = New-Object -ComObject WScript.Shell; $link = $shell.CreateShortcut('{}'); $link.TargetPath = '{}'; $link.WorkingDirectory = '{}'; $link.IconLocation = '{},0'; $link.Description = 'Mirai'; $link.Save()",
        quoted(shortcut.display().to_string()),
        quoted(target.display().to_string()),
        quoted(target.parent().map(|folder| folder.display().to_string()).unwrap_or_default()),
        quoted(target.display().to_string())
    );
    let status = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).status()?;
    anyhow::ensure!(status.success(), "could not create the Start menu shortcut");
    Ok(())
}

/// Adds (or removes) the install folder on the user's PATH so `mirai .` works from any terminal.
/// True when PATH changed.
fn set_on_user_path(folder: &std::path::Path, present: bool) -> Result<bool> {
    let quoted = folder.display().to_string().replace('\'', "''");
    let script = format!(
        "$folder = '{quoted}'; $old = [Environment]::GetEnvironmentVariable('Path', 'User'); if ($null -eq $old) {{ $old = '' }}; \
         $parts = @($old -split ';' | Where-Object {{ $_ -ne '' }}); $has = @($parts | Where-Object {{ $_.TrimEnd('\\') -ieq $folder.TrimEnd('\\') }}).Count -gt 0; \
         if ({want} -and -not $has) {{ [Environment]::SetEnvironmentVariable('Path', (($parts + $folder) -join ';'), 'User'); 'changed' }} \
         elseif (-not {want} -and $has) {{ [Environment]::SetEnvironmentVariable('Path', (($parts | Where-Object {{ $_.TrimEnd('\\') -ine $folder.TrimEnd('\\') }}) -join ';'), 'User'); 'changed' }}",
        want = if present { "$true" } else { "$false" }
    );
    let output = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).output()?;
    anyhow::ensure!(output.status.success(), "could not update PATH: {}", String::from_utf8_lossy(&output.stderr).trim());
    Ok(String::from_utf8_lossy(&output.stdout).contains("changed"))
}

/// Zed's agent entry names the exe that ran `zed-connect`; point it at the installed one.
fn move_zed_entry(old: &std::path::Path, new: &std::path::Path) -> Result<bool> {
    let path = zed_bridge::settings_path();
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(false) };
    let escape = |path: &std::path::Path| path.to_string_lossy().replace('\\', "\\\\");
    let (old_text, new_text) = (escape(old), escape(new));
    if old == new || !text.contains(&old_text) {
        return Ok(false);
    }
    std::fs::copy(&path, path.with_extension("json.bak-mirai"))?;
    std::fs::write(&path, text.replace(&old_text, &new_text))?;
    Ok(true)
}
