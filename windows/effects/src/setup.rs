//! Installs the cursor scheme and the effects for the current user, and puts everything back.
use crate::{atlas::Failure, win::{self, t}};
use std::{env, fs, path::{Path, PathBuf}, process::Command, thread::sleep, time::Duration};

const THEME: &str = "Overlord - Ainz Regalia";
const NAMES: [&str; 17] = [
    "Arrow", "Help", "AppStarting", "Wait", "Crosshair", "IBeam", "NWPen", "No", "SizeNS",
    "SizeWE", "SizeNWSE", "SizeNESW", "SizeAll", "UpArrow", "Hand", "Pin", "Person",
];
const CURSORS: &str = "Control Panel\\Cursors";
const SCHEMES: &str = "Control Panel\\Cursors\\Schemes";
const HOME: &str = "Software\\NazarickFX";
const BACKUP: &str = "Software\\NazarickFX\\Backup";
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPS: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\NazarickFX";
const FOLDER: &str = "Overlord-Regalia";
const EXE: &str = "NazarickFX.exe";

fn root() -> Result<PathBuf, Failure> {
    Ok(PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?).join(FOLDER))
}
fn ours(name: &str) -> bool {
    win::read_text(CURSORS, name).is_some_and(|v| v.to_lowercase().contains(&format!("\\{}\\", FOLDER.to_lowercase())))
}
fn active() -> bool { win::read_text(CURSORS, "").as_deref() == Some(THEME) }

/// Remembers the pointers in use before the first installation, with their registry types.
fn back_up() {
    if active() && win::read_dword(BACKUP, "Saved").is_some() { return; }
    win::delete_tree(BACKUP);
    for name in NAMES { if !ours(name) { win::copy_value(CURSORS, BACKUP, name); } }
    if !active() { for name in ["", "Scheme Source"] { win::copy_value(CURSORS, BACKUP, name); } }
    win::write_dword(BACKUP, "Saved", 1);
}
/// Restores only what this theme still owns; pointers changed by the user stay as they are.
fn restore() {
    let put_back = |name: &str| if !win::copy_value(BACKUP, CURSORS, name) { win::delete_value(CURSORS, name); };
    for name in NAMES { if ours(name) { put_back(name); } }
    if active() { put_back(""); put_back("Scheme Source"); }
    win::delete_value(SCHEMES, THEME);
    win::reload_cursors();
}
fn copy(from: &Path, to: &Path) -> Result<(), Failure> {
    let mut last = None;
    for _ in 0..30 { // A program that has just closed can hold its file for a moment.
        match fs::copy(from, to) { Ok(_) => return Ok(()), Err(e) => last = Some(e) }
        sleep(Duration::from_millis(100));
    }
    Err(format!("{}: {}", to.display(), last.unwrap()).into())
}

pub fn install(source: &Path) -> Result<(), Failure> {
    let root = root()?;
    if root.to_string_lossy().contains(',') { return Err("The profile path contains a comma, which Windows cursor schemes do not support".into()); }
    let (app, cursors) = (root.join("app"), root.join("cursors"));
    // Check everything before the first change.
    let set = source.join("cursors");
    for name in NAMES {
        let file = set.join(format!("{name}.ani"));
        if !win::cursor_loads(&file) { return Err(format!("{}: {}", t("Missing or damaged file", "Файл отсутствует или повреждён"), file.display()).into()); }
    }
    for name in ["seal.png", "super.png"] {
        if !source.join(name).is_file() { return Err(format!("{}: {name}", t("Missing file", "Нет файла")).into()); }
    }
    win::close_running();
    fs::create_dir_all(&app)?;
    fs::create_dir_all(&cursors)?;
    copy(&env::current_exe()?, &app.join(EXE))?;
    for name in ["seal.png", "super.png"] { copy(&source.join(name), &app.join(name))?; }
    for name in NAMES { copy(&set.join(format!("{name}.ani")), &cursors.join(format!("{name}.ani")))?; }

    back_up();
    let paths: Vec<String> = NAMES.iter().map(|n| cursors.join(format!("{n}.ani")).display().to_string()).collect();
    for (name, path) in NAMES.iter().zip(&paths) { win::write_text(CURSORS, name, path); }
    win::write_text(CURSORS, "", THEME);
    win::write_dword(CURSORS, "Scheme Source", 1);
    win::write_text(SCHEMES, THEME, &paths.join(","));
    win::reload_cursors();

    let exe = app.join(EXE).display().to_string();
    win::write_text(RUN, "NazarickFX", &format!("\"{exe}\""));
    for (name, value) in [
        ("DisplayName", THEME.to_string()), ("DisplayVersion", env!("CARGO_PKG_VERSION").to_string()), ("DisplayIcon", exe.clone()),
        ("InstallLocation", root.display().to_string()), ("UninstallString", format!("\"{exe}\" uninstall")),
        ("QuietUninstallString", format!("\"{exe}\" uninstall --quiet")), ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY").to_string()),
    ] { win::write_text(APPS, name, &value); }
    for (name, value) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", 104_000)] { win::write_dword(APPS, name, value); }
    Command::new(app.join(EXE)).current_dir(&app).spawn()?;
    Ok(())
}

pub fn uninstall() -> Result<(), Failure> {
    let root = root()?;
    win::close_running();
    restore();
    win::delete_value(RUN, "NazarickFX");
    win::delete_tree(APPS);
    win::delete_tree(HOME);
    // A running program cannot delete itself, but Windows lets it move away.
    let (here, app) = (env::current_exe()?, root.join("app"));
    if here.starts_with(&app) {
        let _ = fs::rename(&here, env::temp_dir().join(format!("NazarickFX-{}.old", std::process::id())));
        let _ = env::set_current_dir(env::temp_dir());
    }
    for folder in [app, root.join("cursors")] { if folder.exists() { fs::remove_dir_all(folder)?; } }
    let _ = fs::remove_dir(root); // Only when nothing else is left inside.
    Ok(())
}
