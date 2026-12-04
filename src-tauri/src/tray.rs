//! Ícone na bandeja: clique esquerdo mostra a janela; menu "Abrir EmberZap",
//! "Adicionar conta" (e "Remover esta conta" nas extras), "Sair" (e "Sair de todas as contas"
//! na principal com extras); a dica mostra a conta, quando há várias, e o total de não lidas.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Manager, Wry};

use crate::window::show_main;

pub const ID: &str = "main";

fn menu<M: Manager<Wry>>(app: &M) -> tauri::Result<Menu<Wry>> {
    let open = MenuItem::with_id(app, "open", "Abrir EmberZap", true, None::<&str>)?;
    let add = MenuItem::with_id(app, "add-account", "Adicionar conta", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &add, &separator, &quit])?;
    // Conta extra: pode ser removida. Principal com extras: sair de todas de uma vez.
    if emberzap_desktop::profile().is_some() {
        let remove = MenuItem::with_id(
            app,
            "remove-account",
            "Remover esta conta",
            true,
            None::<&str>,
        )?;
        menu.insert(&remove, 2)?;
    } else if !crate::accounts::extra_ids().is_empty() {
        let quit_all = MenuItem::with_id(
            app,
            "quit-all",
            "Sair de todas as contas",
            true,
            None::<&str>,
        )?;
        menu.append(&quit_all)?;
    }
    Ok(menu)
}

/// Remonta o menu (uma conta foi adicionada: aparece "Sair de todas as contas").
pub fn refresh_menu(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(ID)
        && let Ok(menu) = menu(app)
    {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn setup(app: &App) -> tauri::Result<()> {
    let menu = menu(app)?;
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip(tooltip(crate::DISPLAY_NAME, 0))
        .menu(&menu)
        .show_menu_on_left_click(false);
    // A marca (Emblema Z); com outro ícone escolhido, `app_icon::apply` troca logo depois.
    if let Some(icon) = crate::app_icon::tray_icon().or_else(|| app.default_window_icon().cloned())
    {
        builder = builder.icon(icon);
    }
    builder
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "add-account" => {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = crate::accounts::add(&app);
                });
            }
            "remove-account" => crate::accounts::remove_current(app),
            "quit" => crate::lifecycle::quit(app),
            "quit-all" => crate::accounts::quit_all(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn tooltip(name: &str, unread: u32) -> String {
    match unread {
        0 => name.to_owned(),
        1 => format!("{name} — 1 mensagem não lida"),
        n => format!("{name} — {n} mensagens não lidas"),
    }
}

/// Dica com o nome da janela (com a conta, quando há várias) e as não lidas.
pub fn set_unread(app: &AppHandle, unread: u32) {
    if let Some(tray) = app.tray_by_id(ID) {
        let name = crate::accounts::title(&app.state::<crate::state::AppState>());
        let _ = tray.set_tooltip(Some(tooltip(&name, unread)));
    }
}
