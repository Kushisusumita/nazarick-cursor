#![windows_subsystem = "windows"]
use nazarick_fx::{app, setup, win::{self, t}};
use std::process::exit;

fn main() {
    win::make_dpi_aware();
    let folder = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    let words: Vec<String> = std::env::args().skip(1).collect();
    let quiet = words.iter().any(|w| w == "--quiet");
    // Installation errors are always shown; only a quiet removal stays silent.
    let finish = |result: Result<(), nazarick_fx::atlas::Failure>, done: &str, silent: bool| match result {
        Ok(()) => if !quiet { win::message(done, false) },
        Err(e) => { if silent { eprintln!("{e}") } else { win::message(&e.to_string(), true) } exit(1) }
    };
    match words.first().map(String::as_str) {
        Some("install") => return finish(setup::install(&folder), t(
            "Done! The cursors and effects are on.\nSettings: right-click the ruby in the tray.\nTo remove: Settings > Apps > Overlord - Ainz Regalia.",
            "Готово! Курсоры и эффекты включены.\nНастройки: правый щелчок по рубину в трее.\nУдалить: Параметры > Приложения > Overlord - Ainz Regalia."), false),
        Some("uninstall") => return finish(setup::uninstall(), t("Removed. Your previous cursors are back.", "Удалено. Прежние курсоры возвращены."), quiet),
        _ => {}
    }
    let Some(_instance) = win::single_instance("Local\\Nazarick.Regalia.FX.v1") else {
        return win::message(t("The effects are already running. Right-click the ruby in the tray for the menu.",
            "Эффекты уже запущены. Меню открывается правой кнопкой по рубину в области уведомлений."), false);
    };
    if !folder.join("seal.png").is_file() {
        return win::message(t("Extract the whole archive first: seal.png must be next to NazarickFX.exe.",
            "Распакуйте архив целиком. Рядом с NazarickFX.exe нужен файл seal.png."), false);
    }
    if let Err(error) = app::run(&folder) {
        win::message(&format!("{}\n{error}", t("The cursor effects could not be shown.", "Не удалось показать эффекты курсора.")), true);
    }
}
