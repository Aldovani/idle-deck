//! Ícone na bandeja do sistema e "abrir com o sistema".
//!
//! - Fechar a janela esconde o app na bandeja: as contas continuam rodando.
//! - Menu da bandeja: mostrar, recarregar todas, abrir com o sistema, sair.
//! - Quando aberto pelo sistema (login), o app vai para a bandeja logo após abrir.

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};
use tauri_plugin_autostart::ManagerExt;

/// Argumento passado pelo "abrir com o sistema" para começar escondido.
pub const START_HIDDEN_ARG: &str = "--minimized";

pub fn started_hidden() -> bool {
    std::env::args().any(|a| a == START_HIDDEN_ARG)
}

/// Aberto pelo sistema no login: esconde a janela na bandeja logo depois de abrir.
///
/// A janela precisa aparecer uma vez antes: no Linux, páginas de uma janela que
/// nunca foi exibida ficam com os timers parados. Escondida depois, tudo continua
/// rodando normalmente.
pub fn hide_after_startup(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        if let Some(window) = app.get_window("main") {
            let _ = window.hide();
        }
    });
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Mostrar Idle Deck", true, None::<&str>)?;
    let reload_all = MenuItem::with_id(app, "reload_all", "Recarregar todas as contas", true, None::<&str>)?;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Abrir com o sistema",
        true,
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?;
    let updates = MenuItem::with_id(app, "updates", "Procurar atualizações", true, None::<&str>)?;
    let exportar = MenuItem::with_id(app, "exportar", "Exportar contas…", true, None::<&str>)?;
    let importar = MenuItem::with_id(app, "importar", "Importar contas…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Sair do Idle Deck", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &PredefinedMenuItem::separator(app)?,
            &reload_all,
            &autostart,
            &updates,
            &PredefinedMenuItem::separator(app)?,
            &exportar,
            &importar,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Idle Deck")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "reload_all" => crate::reload_all(app),
            "autostart" => {
                // O item já trocou de estado ao ser clicado.
                let want = autostart.is_checked().unwrap_or(false);
                let result = if want {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
                if let Err(e) = result {
                    eprintln!("[idle-deck] falha ao configurar abrir com o sistema: {e}");
                    let _ = autostart.set_checked(!want);
                }
            }
            "updates" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { crate::atualizacao::check(&app, true).await });
            }
            "exportar" => crate::transferir::exportar_dialogo(app),
            "importar" => crate::transferir::importar_dialogo(app),
            "quit" => app.exit(0),
            _ => {}
        })
        // Clique esquerdo no ícone abre a janela (no Linux o ícone só abre o menu).
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
