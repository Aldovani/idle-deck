//! Exportar e importar a lista de contas (para levar para outro PC).
//!
//! O arquivo leva nome, URL e as opções de cada conta, mas não o login: a sessão
//! fica nos dados do navegador interno e não é portável. Ao importar, cada conta
//! vira uma conta nova (é preciso entrar de novo). Contas que já existem (mesmo
//! nome e URL) são puladas, então importar o mesmo arquivo duas vezes não duplica.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::{memoria, monitor, normalize_url, pausa, retomar, schedule, Account, AppState};

const VERSAO: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Arquivo {
    idle_deck: u32,
    contas: Vec<Conta>,
}

/// Uma conta no arquivo: tudo menos o id e o estado do momento.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Conta {
    name: String,
    url: String,
    #[serde(default)]
    muted: bool,
    #[serde(default = "um")]
    zoom: f64,
    #[serde(default)]
    reload_hours: u32,
    #[serde(default)]
    retake: String,
    #[serde(default)]
    reload_mem_mb: u32,
    #[serde(default)]
    pause_at: String,
    #[serde(default)]
    economia: u32,
}

fn um() -> f64 {
    1.0
}

fn exportar(contas: &[Account]) -> String {
    let arquivo = Arquivo {
        idle_deck: VERSAO,
        contas: contas
            .iter()
            .map(|a| Conta {
                name: a.name.clone(),
                url: a.url.clone(),
                muted: a.muted,
                zoom: a.zoom,
                reload_hours: a.reload_hours,
                retake: a.retake.clone(),
                reload_mem_mb: a.reload_mem_mb,
                pause_at: a.pause_at.clone(),
                economia: a.economia,
            })
            .collect(),
    };
    serde_json::to_string_pretty(&arquivo).unwrap_or_default()
}

/// Id novo e único mesmo para várias contas criadas no mesmo instante.
pub(crate) fn novo_id() -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("{:x}", nanos + SEQ.fetch_add(1, Ordering::Relaxed) as u128)
}

/// Contas do arquivo que ainda não existem, e quantas foram puladas por já existir.
/// Opções inválidas (arquivo editado à mão, versão nova) voltam ao padrão.
fn importar(texto: &str, existentes: &[Account]) -> Result<(Vec<Account>, usize), String> {
    let arquivo: Arquivo =
        serde_json::from_str(texto).map_err(|_| "o arquivo não é uma lista de contas do Idle Deck".to_string())?;
    let mut novas: Vec<Account> = Vec::new();
    let mut puladas = 0;
    for c in arquivo.contas {
        let url = normalize_url(&c.url).map_err(|e| format!("conta \"{}\": {e}", c.name))?.to_string();
        let name: String = c.name.trim().chars().take(40).collect();
        let name = if name.is_empty() { "conta".to_string() } else { name };
        if existentes.iter().chain(&novas).any(|a| a.name == name && a.url == url) {
            puladas += 1;
            continue;
        }
        novas.push(Account {
            id: novo_id(),
            name,
            url,
            muted: c.muted,
            zoom: if c.zoom.is_finite() { c.zoom.clamp(crate::ZOOM_MIN, crate::ZOOM_MAX) } else { 1.0 },
            reload_hours: if schedule::ALLOWED_HOURS.contains(&c.reload_hours) { c.reload_hours } else { 0 },
            paused: false,
            retake: retomar::parse(&c.retake).map(retomar::texto).unwrap_or_default(),
            reload_mem_mb: if memoria::LIMITES_MB.contains(&c.reload_mem_mb) { c.reload_mem_mb } else { 0 },
            pause_at: pausa::parse(&c.pause_at).map(pausa::texto).unwrap_or_default(),
            auto_paused: false,
            economia: if crate::ECONOMIA_FPS.contains(&c.economia) { c.economia } else { 0 },
        });
    }
    Ok((novas, puladas))
}

/// Pasta onde o seletor de arquivo começa (senão é a pasta de onde o app foi aberto).
fn pasta_inicial(app: &AppHandle) -> PathBuf {
    let p = app.path();
    p.document_dir().or_else(|_| p.home_dir()).unwrap_or_default()
}

/// Pergunta onde salvar e exporta a lista de contas.
pub fn exportar_dialogo(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_directory(pasta_inicial(app))
        .set_title("Exportar contas do Idle Deck")
        .set_file_name("idle-deck-contas.json")
        .add_filter("Lista de contas", &["json"])
        .save_file(move |caminho| {
            let Some(caminho) = caminho.and_then(|c| c.into_path().ok()) else { return };
            let contas = handle.state::<AppState>().accounts.lock().unwrap().clone();
            match fs::write(&caminho, exportar(&contas)) {
                Ok(()) => monitor::notify(
                    &handle,
                    "Contas exportadas",
                    &format!(
                        "{} {} em {}. O login não vai junto: no outro PC, entre em cada conta de novo.",
                        contas.len(),
                        if contas.len() == 1 { "conta salva" } else { "contas salvas" },
                        caminho.display()
                    ),
                ),
                Err(e) => monitor::notify(&handle, "Não consegui exportar as contas", &e.to_string()),
            }
        });
}

/// Pergunta qual arquivo importar e adiciona as contas novas.
pub fn importar_dialogo(app: &AppHandle) {
    let handle = app.clone();
    app.dialog()
        .file()
        .set_title("Importar contas para o Idle Deck")
        .set_directory(pasta_inicial(app))
        .add_filter("Lista de contas", &["json"])
        .pick_file(move |caminho| {
            let Some(caminho) = caminho.and_then(|c| c.into_path().ok()) else { return };
            // Criar as contas não pode rodar na thread principal.
            std::thread::spawn(move || {
                if let Err(e) = importar_arquivo(&handle, caminho) {
                    monitor::notify(&handle, "Não consegui importar as contas", &e);
                }
            });
        });
}

fn importar_arquivo(app: &AppHandle, caminho: PathBuf) -> Result<(), String> {
    let texto = fs::read_to_string(&caminho).map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    let existentes = state.accounts.lock().unwrap().clone();
    let (novas, puladas) = importar(&texto, &existentes)?;
    if !novas.is_empty() {
        // Grava a lista antes de criar as páginas: se o app fechar no meio, as contas ficam.
        {
            let mut accounts = state.accounts.lock().unwrap();
            accounts.extend(novas.iter().cloned());
            state.save(&accounts)?;
        }
        let window = app.get_window("main").ok_or("janela principal não encontrada")?;
        for acc in &novas {
            crate::spawn_account(app, &window, acc)?;
        }
        crate::relayout(app);
        let _ = app.emit_to("toolbar", "accounts-changed", ());
    }
    let mut msg = match novas.len() {
        0 => "Nenhuma conta nova".to_string(),
        1 => "1 conta importada. Entre nela para começar a jogar".to_string(),
        n => format!("{n} contas importadas. Entre em cada uma para começar a jogar"),
    };
    if puladas > 0 {
        msg += &format!(" ({puladas} já {})", if puladas == 1 { "existia" } else { "existiam" });
    }
    monitor::notify(app, "Importação concluída", &(msg + "."));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conta(name: &str, url: &str) -> Account {
        Account {
            id: novo_id(),
            name: name.into(),
            url: url.into(),
            muted: true,
            zoom: 0.8,
            reload_hours: 4,
            paused: true,
            retake: "23:30".into(),
            reload_mem_mb: 1024,
            pause_at: "01:00-07:00".into(),
            auto_paused: true,
            economia: 10,
        }
    }

    #[test]
    fn exporta_e_importa_as_opcoes() {
        let origem = vec![conta("Conta 1", "https://pokeidle.io/"), conta("Conta 2", "https://pokeidle.io/")];
        let (novas, puladas) = importar(&exportar(&origem), &[]).unwrap();
        assert_eq!(puladas, 0);
        assert_eq!(novas.len(), 2);
        let n = &novas[0];
        assert_eq!((n.name.as_str(), n.url.as_str()), ("Conta 1", "https://pokeidle.io/"));
        assert_eq!((n.muted, n.zoom, n.reload_hours, n.reload_mem_mb), (true, 0.8, 4, 1024));
        assert_eq!((n.retake.as_str(), n.pause_at.as_str()), ("23:30", "01:00-07:00"));
        assert_eq!(n.economia, 10);
        // Estado do momento não viaja: a conta chega acordada e com id novo.
        assert!(!n.paused && !n.auto_paused);
        assert_ne!(n.id, origem[0].id);
        assert_ne!(novas[0].id, novas[1].id);
    }

    #[test]
    fn nao_duplica_o_que_ja_existe() {
        let origem = vec![conta("Conta 1", "https://pokeidle.io/"), conta("Conta 2", "https://pokeidle.io/")];
        let ja = vec![conta("Conta 1", "https://pokeidle.io/")];
        let (novas, puladas) = importar(&exportar(&origem), &ja).unwrap();
        assert_eq!((novas.len(), puladas), (1, 1));
        assert_eq!(novas[0].name, "Conta 2");
    }

    #[test]
    fn opcoes_invalidas_voltam_ao_padrao() {
        let texto = r#"{"idle_deck":1,"contas":[{"name":"  X  ","url":"pokeidle.io","zoom":9,
            "reload_hours":5,"retake":"tarde","reload_mem_mb":7,"pause_at":"1-2","economia":7,"futuro":true}]}"#;
        let (novas, _) = importar(texto, &[]).unwrap();
        let n = &novas[0];
        assert_eq!((n.name.as_str(), n.url.as_str()), ("X", "https://pokeidle.io/"));
        assert_eq!((n.zoom, n.reload_hours, n.reload_mem_mb), (crate::ZOOM_MAX, 0, 0));
        assert_eq!((n.retake.as_str(), n.pause_at.as_str()), ("", ""));
        assert_eq!(n.economia, 0);
    }

    #[test]
    fn recusa_arquivo_que_nao_e_lista() {
        assert!(importar("[1,2,3]", &[]).is_err());
        assert!(importar("isso não é json", &[]).is_err());
        assert!(importar(r#"{"idle_deck":1,"contas":[{"name":"x","url":""}]}"#, &[]).is_err());
    }
}
