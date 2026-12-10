//! Ícone na bandeja do sistema e "abrir com o sistema".
//!
//! - Fechar a janela esconde o app na bandeja: as contas continuam rodando.
//! - Menu da bandeja: mostrar, cada conta com o status (clicar abre a conta),
//!   recarregar todas, abrir com o sistema, exportar/importar, sair. A dica do
//!   ícone resume quantas contas estão no ar.
//! - Quando aberto pelo sistema (login), o app vai para a bandeja logo após abrir.

use std::{sync::Mutex, thread, time::Duration};

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, Wry,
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

/// Item do menu de uma conta: `conta:<id>`.
const ID_CONTA: &str = "conta:";
/// De quanto em quanto tempo o menu confere se algo mudou.
const CONFERIR: Duration = Duration::from_secs(2);

/// Linha de uma conta no menu, com a bolinha de status.
fn linha(nome: &str, paused: bool, status: Option<&str>) -> String {
    let (bolinha, texto) = if paused {
        ("⏸", "pausada")
    } else {
        match status {
            Some("ok") => ("🟢", "no ar"),
            Some("loading") | None => ("⚪", "carregando"),
            Some("retrying") => ("🟡", "sem conexão, tentando de novo"),
            Some("crashed") => ("🟡", "caiu, recarregando"),
            Some("frozen") => ("🟡", "travou, recarregando"),
            Some("waiting") => ("🟡", "o jogo está esperando"),
            Some("taken") => ("🔴", "aberta em outro lugar"),
            Some("blocked") => ("🔴", "parada por um aviso do jogo"),
            Some("login") => ("🔴", "precisa entrar na conta"),
            Some(outro) => ("⚪", outro),
        }
    };
    format!("{bolinha} {nome} — {texto}")
}

/// Resumo para a dica do ícone: "3 no ar · 1 precisa de você".
fn resumo(linhas: &[(String, String)]) -> String {
    let conta = |b: &str| linhas.iter().filter(|(_, l)| l.starts_with(b)).count();
    let partes: Vec<String> = [
        (conta("🟢"), "no ar"),
        (conta("🟡"), "tentando voltar"),
        (conta("🔴"), "precisa de você"),
        (conta("⏸"), "pausada"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, t)| if t == "pausada" && n > 1 { format!("{n} pausadas") } else { format!("{n} {t}") })
    .collect();
    if partes.is_empty() {
        "Idle Deck".into()
    } else {
        format!("Idle Deck · {}", partes.join(" · "))
    }
}

/// (id, linha) de cada conta, na ordem da barra.
fn linhas(app: &AppHandle) -> Vec<(String, String)> {
    let contas: Vec<(String, String, bool)> = app
        .state::<crate::AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .map(|a| (a.id.clone(), a.name.clone(), a.paused))
        .collect();
    contas
        .into_iter()
        .map(|(id, nome, paused)| {
            let l = linha(&nome, paused, crate::status_atual(app, &id));
            (id, l)
        })
        .collect()
}

fn montar(app: &AppHandle, contas: &[(String, String)]) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;
    menu.append(&MenuItem::with_id(app, "show", "Mostrar Idle Deck", true, None::<&str>)?)?;
    if !contas.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        for (id, l) in contas {
            menu.append(&MenuItem::with_id(app, format!("{ID_CONTA}{id}"), l, true, None::<&str>)?)?;
        }
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "reload_all", "Recarregar todas as contas", true, None::<&str>)?)?;
    menu.append(&CheckMenuItem::with_id(
        app,
        "autostart",
        "Abrir com o sistema",
        true,
        app.autolaunch().is_enabled().unwrap_or(false),
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, "updates", "Procurar atualizações", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "exportar", "Exportar contas…", true, None::<&str>)?)?;
    menu.append(&MenuItem::with_id(app, "importar", "Importar contas…", true, None::<&str>)?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(app, "quit", "Sair do Idle Deck", true, None::<&str>)?)?;
    Ok(menu)
}

/// Último conteúdo mostrado no menu (só refaz quando muda).
#[derive(Default)]
struct Bandeja(Mutex<Option<Vec<(String, String)>>>);

/// Refaz o menu e a dica do ícone se as contas ou os status mudaram.
fn atualizar(app: &AppHandle) {
    let atual = linhas(app);
    {
        let bandeja = app.state::<Bandeja>();
        let mut ultimo = bandeja.0.lock().unwrap();
        if ultimo.as_ref() == Some(&atual) {
            return;
        }
        *ultimo = Some(atual.clone());
    }
    let handle = app.clone();
    // Menus só se mexem na thread principal.
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = handle.tray_by_id("main") else { return };
        match montar(&handle, &atual) {
            Ok(menu) => {
                let _ = tray.set_menu(Some(menu));
            }
            Err(e) => eprintln!("[idle-deck] não consegui montar o menu da bandeja: {e}"),
        }
        let _ = tray.set_tooltip(Some(resumo(&atual)));
    });
}

/// Força refazer o menu (ex.: "abrir com o sistema" mudou).
fn refazer(app: &AppHandle) {
    *app.state::<Bandeja>().0.lock().unwrap() = None;
    atualizar(app);
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Bandeja::default());
    let atual = linhas(app);
    let menu = montar(app, &atual)?;
    *app.state::<Bandeja>().0.lock().unwrap() = Some(atual.clone());

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip(resumo(&atual))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "reload_all" => crate::reload_all(app),
            "autostart" => {
                // O menu é refeito com o estado de verdade (inclusive se falhar).
                let want = !app.autolaunch().is_enabled().unwrap_or(false);
                let result = if want {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
                if let Err(e) = result {
                    eprintln!("[idle-deck] falha ao configurar abrir com o sistema: {e}");
                }
                refazer(app);
            }
            "updates" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move { crate::atualizacao::check(&app, true).await });
            }
            "exportar" => crate::transferir::exportar_dialogo(app),
            "importar" => crate::transferir::importar_dialogo(app),
            "quit" => app.exit(0),
            id => {
                if let Some(conta) = id.strip_prefix(ID_CONTA) {
                    crate::monitor::abrir(app, Some(conta.to_string()));
                }
            }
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

    let app = app.clone();
    thread::spawn(move || loop {
        thread::sleep(CONFERIR);
        atualizar(&app);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_e_resumo() {
        let l = vec![
            ("a".into(), linha("Principal", false, Some("ok"))),
            ("b".into(), linha("Conta 2", false, Some("taken"))),
            ("c".into(), linha("Conta 3", true, Some("ok"))),
            ("d".into(), linha("Conta 4", true, None)),
            ("e".into(), linha("Conta 5", false, Some("retrying"))),
        ];
        assert_eq!(l[0].1, "🟢 Principal — no ar");
        assert_eq!(l[1].1, "🔴 Conta 2 — aberta em outro lugar");
        assert_eq!(l[2].1, "⏸ Conta 3 — pausada");
        assert_eq!(
            resumo(&l),
            "Idle Deck · 1 no ar · 1 tentando voltar · 1 precisa de você · 2 pausadas"
        );
        assert_eq!(resumo(&[]), "Idle Deck");
    }
}
