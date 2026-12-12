//! Conta numa janela própria ("pop out").
//!
//! A página da conta sai da janela principal e vai para uma janela só dela, sem
//! recarregar (o jogo continua de onde estava). Fechar essa janela devolve a
//! página para a janela principal. Pausar ou remover a conta fecha a janela.
//! Não fica salvo: ao abrir o app, todas as contas voltam para a janela principal.

use std::{collections::HashSet, sync::Mutex};

use tauri::{window::WindowBuilder, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WindowEvent};

use crate::{relayout, webview_label, AppState};

/// Ids das contas que estão numa janela própria.
#[derive(Default)]
pub struct Soltas(Mutex<HashSet<String>>);

impl Soltas {
    pub fn contem(&self, id: &str) -> bool {
        self.0.lock().unwrap().contains(id)
    }

    pub fn contas(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.lock().unwrap().iter().cloned().collect();
        v.sort();
        v
    }
}

pub fn janela_label(id: &str) -> String {
    format!("solta-{id}")
}

const TAMANHO_PADRAO: (f64, f64) = (1000.0, 700.0);
const TAMANHO_MINIMO: (f64, f64) = (320.0, 240.0);

/// Tamanho da janela nova: o que a conta já tinha na grade, se for razoável.
fn tamanho_inicial(atual: Option<(f64, f64)>) -> (f64, f64) {
    match atual {
        Some((w, h)) if w >= 480.0 && h >= 360.0 => (w, h),
        _ => TAMANHO_PADRAO,
    }
}

fn avisar(app: &AppHandle) {
    let _ = app.emit_to("toolbar", "soltas-changed", app.state::<Soltas>().contas());
}

/// A página ocupa a janela toda.
fn encaixar(app: &AppHandle, id: &str) {
    let (Some(win), Some(wv)) = (app.get_window(&janela_label(id)), app.get_webview(&webview_label(id))) else {
        return;
    };
    let (Ok(scale), Ok(size)) = (win.scale_factor(), win.inner_size()) else { return };
    let size = size.to_logical::<f64>(scale);
    let _ = wv.set_position(LogicalPosition::new(0.0, 0.0));
    let _ = wv.set_size(LogicalSize::new(size.width, size.height));
}

/// Põe a conta numa janela própria (ou traz para a frente, se já está).
#[tauri::command]
pub async fn soltar_conta(app: AppHandle, id: String) -> Result<(), String> {
    if let Some(win) = app.get_window(&janela_label(&id)) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    let nome = {
        let state = app.state::<AppState>();
        let accounts = state.accounts.lock().unwrap();
        let acc = accounts.iter().find(|a| a.id == id).ok_or("conta não encontrada")?;
        if acc.paused {
            return Err("A conta está pausada: ligue-a antes de abrir numa janela".into());
        }
        acc.name.clone()
    };
    let wv = app.get_webview(&webview_label(&id)).ok_or("A página da conta ainda não abriu")?;
    let atual = match (wv.size(), wv.window().scale_factor()) {
        (Ok(s), Ok(scale)) => Some(s.to_logical::<f64>(scale)).map(|s: LogicalSize<f64>| (s.width, s.height)),
        _ => None,
    };
    let (w, h) = tamanho_inicial(atual);
    let win = WindowBuilder::new(&app, janela_label(&id))
        .title(format!("{nome} · Idle Deck"))
        .inner_size(w, h)
        .min_inner_size(TAMANHO_MINIMO.0, TAMANHO_MINIMO.1)
        .build()
        .map_err(|e| e.to_string())?;

    // Se for o foco da janela principal, a principal volta para a grade.
    {
        let state = app.state::<AppState>();
        let mut focused = state.focused.lock().unwrap();
        if focused.as_deref() == Some(id.as_str()) {
            *focused = None;
            let _ = app.emit_to("toolbar", "focus-changed", None::<String>);
        }
    }
    app.state::<Soltas>().0.lock().unwrap().insert(id.clone());
    if let Err(e) = wv.reparent(&win) {
        app.state::<Soltas>().0.lock().unwrap().remove(&id);
        let _ = win.destroy();
        return Err(format!("não consegui mover a página: {e}"));
    }
    encaixar(&app, &id);
    relayout(&app);
    avisar(&app);

    let h = app.clone();
    let conta = id.clone();
    win.on_window_event(move |event| match event {
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => encaixar(&h, &conta),
        WindowEvent::CloseRequested { api, .. } => {
            // Primeiro a página volta para a principal; depois a janela fecha.
            api.prevent_close();
            let h = h.clone();
            let conta = conta.clone();
            tauri::async_runtime::spawn(async move { devolver(&h, &conta) });
        }
        _ => {}
    });
    Ok(())
}

/// Traz a página de volta para a janela principal e fecha a janela própria.
#[tauri::command]
pub async fn juntar_conta(app: AppHandle, id: String) {
    devolver(&app, &id);
}

fn devolver(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().0.lock().unwrap().remove(id) {
        return;
    }
    if let (Some(wv), Some(main)) = (app.get_webview(&webview_label(id)), app.get_window("main")) {
        if let Err(e) = wv.reparent(&main) {
            eprintln!("[idle-deck] não consegui devolver a conta {id}: {e}");
        }
    }
    if let Some(win) = app.get_window(&janela_label(id)) {
        let _ = win.destroy();
    }
    relayout(app);
    avisar(app);
}

/// A página da conta vai fechar (pausa ou remoção): a janela própria fecha junto.
pub fn esquecer(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().0.lock().unwrap().remove(id) {
        return;
    }
    if let Some(win) = app.get_window(&janela_label(id)) {
        let _ = win.destroy();
    }
    avisar(app);
}

/// A página foi recriada na janela principal (travou, economia trocada): se a
/// conta estava numa janela própria, volta para ela.
pub fn depois_de_recriar(app: &AppHandle, id: &str) {
    if !app.state::<Soltas>().contem(id) {
        return;
    }
    let (Some(wv), Some(win)) = (app.get_webview(&webview_label(id)), app.get_window(&janela_label(id))) else {
        return;
    };
    if wv.reparent(&win).is_ok() {
        encaixar(app, id);
    }
}

#[tauri::command]
pub fn contas_soltas(app: AppHandle) -> Vec<String> {
    app.state::<Soltas>().contas()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janela_comeca_do_tamanho_da_conta() {
        assert_eq!(tamanho_inicial(Some((800.0, 600.0))), (800.0, 600.0));
        // Pequena demais (ou encolhida, fora de vista): tamanho padrão.
        assert_eq!(tamanho_inicial(Some((1.0, 1.0))), TAMANHO_PADRAO);
        assert_eq!(tamanho_inicial(Some((400.0, 900.0))), TAMANHO_PADRAO);
        assert_eq!(tamanho_inicial(None), TAMANHO_PADRAO);
    }
}
