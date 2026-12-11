//! Barra de título desenhada pela interface (a da janela fica desligada).
//!
//! No Linux e no Windows os botões (minimizar, maximizar, fechar) são da
//! interface e seguem o lado e a ordem do sistema. No macOS a barra é
//! transparente e os botões coloridos continuam sendo os do sistema.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Botoes {
    /// "linux", "windows" ou "macos".
    pub plataforma: &'static str,
    pub esquerda: Vec<String>,
    pub direita: Vec<String>,
}

#[cfg(any(not(target_os = "macos"), test))]
const CONHECIDOS: [&str; 3] = ["minimize", "maximize", "close"];

#[cfg(any(not(target_os = "macos"), test))]
/// Lê o `gtk-decoration-layout` (ex.: "appmenu:minimize,maximize,close"): o
/// que vem antes do ":" fica à esquerda. Só os três botões contam.
fn parse_layout(layout: &str) -> (Vec<String>, Vec<String>) {
    let lado = |s: &str| -> Vec<String> {
        s.split(',').map(str::trim).filter(|b| CONHECIDOS.contains(b)).map(String::from).collect()
    };
    match layout.split_once(':') {
        Some((esq, dir)) => (lado(esq), lado(dir)),
        None => (lado(layout), Vec::new()),
    }
}

#[cfg(target_os = "linux")]
fn do_sistema() -> Botoes {
    use gtk::prelude::ObjectExt;
    let layout = gtk::Settings::default()
        .and_then(|s| s.property::<Option<String>>("gtk-decoration-layout"))
        .unwrap_or_else(|| ":minimize,maximize,close".into());
    let (esquerda, direita) = parse_layout(&layout);
    // Layout sem nenhum botão conhecido: sem como fechar a janela pelo mouse.
    if esquerda.is_empty() && direita.is_empty() {
        let (esquerda, direita) = parse_layout(":minimize,maximize,close");
        return Botoes { plataforma: "linux", esquerda, direita };
    }
    Botoes { plataforma: "linux", esquerda, direita }
}

#[cfg(target_os = "windows")]
fn do_sistema() -> Botoes {
    let (esquerda, direita) = parse_layout(":minimize,maximize,close");
    Botoes { plataforma: "windows", esquerda, direita }
}

#[cfg(target_os = "macos")]
fn do_sistema() -> Botoes {
    Botoes { plataforma: "macos", esquerda: Vec::new(), direita: Vec::new() }
}

/// Que botões desenhar e de que lado. Síncrono: no Linux lê o GTK na thread principal.
#[tauri::command]
pub fn janela_botoes() -> Botoes {
    do_sistema()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lado_e_ordem_dos_botoes() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_layout(":minimize,maximize,close"), (v(&[]), v(&["minimize", "maximize", "close"])));
        assert_eq!(parse_layout("close,minimize,maximize:"), (v(&["close", "minimize", "maximize"]), v(&[])));
        assert_eq!(parse_layout("appmenu:close"), (v(&[]), v(&["close"])));
        assert_eq!(parse_layout("icon, close : menu"), (v(&["close"]), v(&[])));
        assert_eq!(parse_layout(""), (v(&[]), v(&[])));
    }
}
