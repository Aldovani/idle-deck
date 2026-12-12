//! Lives da Twitch e da Kick (para ganhar os pontos do canal assistindo).
//!
//! Uma conta cuja URL é de um canal (`twitch.tv/<canal>`, `kick.com/<canal>`) é
//! uma live. Diferenças para as contas de jogo:
//!
//! - **login único por site**: todas as contas da Twitch usam a mesma sessão
//!   (`sessions/site-twitch`), e as da Kick outra. Entrou numa, vale para todas.
//! - **menor qualidade de vídeo**: escolhida antes de o player carregar (`SCRIPT`).
//! - **ao vivo ou offline**: conferido de fora, sem abrir a página, a cada
//!   `CHECK_EVERY`. Com a opção "fechar quando offline", a página fecha quando a
//!   live acaba (não gasta memória nem CPU) e abre de novo quando volta. Abrir na
//!   mão um canal offline vale até a próxima live acabar.
//! - **pontos**: na Twitch, lidos da página; na Kick, pedidos pela página à API
//!   do site (`/api/v2/channels/<canal>/points`, com a sessão logada). Mostrados
//!   no cartão e somados no resumo do dia.

use std::{
    collections::HashMap,
    sync::Mutex,
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Url};

use crate::{pausar, platform, webview_label, Account, AppState};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Site {
    Twitch,
    Kick,
}

impl Site {
    fn slug(self) -> &'static str {
        match self {
            Site::Twitch => "twitch",
            Site::Kick => "kick",
        }
    }

    fn nome(self) -> &'static str {
        match self {
            Site::Twitch => "Twitch",
            Site::Kick => "Kick",
        }
    }

    /// Roda antes da página: deixa o player na menor qualidade (quem quiser
    /// troca no próprio player; na próxima carga volta para a menor).
    pub fn script(self) -> &'static str {
        match self {
            Site::Twitch => {
                r#"try{localStorage.setItem("video-quality",JSON.stringify({default:"160p30"}))}catch(e){}"#
            }
            // O player da Kick procura uma qualidade com exatamente esta altura (senão, automática).
            Site::Kick => r#"try{sessionStorage.setItem("stream_quality","160")}catch(e){}"#,
        }
    }
}

/// Endereços da Twitch que não são canais.
const TWITCH_RESERVADOS: &[&str] = &[
    "directory", "downloads", "jobs", "login", "logout", "messages", "p", "prime", "search", "settings",
    "signup", "subscriptions", "turbo", "videos", "wallet", "drops", "inventory", "friends", "following",
];
/// Endereços da Kick que não são canais.
const KICK_RESERVADOS: &[&str] = &[
    "browse", "categories", "category", "following", "search", "settings", "dashboard", "terms-of-service",
    "privacy-policy", "community-guidelines", "dmca-policy", "video", "clips", "drops",
];

/// Em teste (debug), um servidor local faz o papel da Twitch ou da Kick:
/// `IDLE_DECK_TWITCH_HOST=127.0.0.1:8781`.
fn host_de_teste(site: Site) -> Option<String> {
    #[cfg(debug_assertions)]
    {
        let var = match site {
            Site::Twitch => "IDLE_DECK_TWITCH_HOST",
            Site::Kick => "IDLE_DECK_KICK_HOST",
        };
        return std::env::var(var).ok().filter(|h| !h.is_empty());
    }
    #[allow(unreachable_code)]
    {
        let _ = site;
        None
    }
}

/// Site da URL (só pelo endereço, com ou sem canal).
pub fn site(url: &str) -> Option<Site> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let host_porta = match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.clone(),
    };
    for s in [Site::Twitch, Site::Kick] {
        if host_de_teste(s).is_some_and(|h| h == host_porta) {
            return Some(s);
        }
    }
    let e = |dominio: &str| host == dominio || host.ends_with(&format!(".{dominio}"));
    if e("twitch.tv") {
        Some(Site::Twitch)
    } else if e("kick.com") {
        Some(Site::Kick)
    } else {
        None
    }
}

/// Canal da URL (`twitch.tv/gaules` -> Twitch, "gaules"). Só a página do canal.
pub fn canal(url: &str) -> Option<(Site, String)> {
    let site = site(url)?;
    let parsed = Url::parse(url).ok()?;
    let mut partes = parsed.path_segments()?.filter(|p| !p.is_empty());
    let nome = partes.next()?.to_ascii_lowercase();
    if partes.next().is_some() {
        return None; // twitch.tv/canal/videos, kick.com/canal/clips...
    }
    let reservados = match site {
        Site::Twitch => TWITCH_RESERVADOS,
        Site::Kick => KICK_RESERVADOS,
    };
    let valido = !reservados.contains(&nome.as_str())
        && nome.len() <= 40
        && nome.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    valido.then_some((site, nome))
}

/// Pasta (ou perfil) de sessão da conta: a do site para Twitch e Kick, a da
/// própria conta para o resto.
pub fn sessao(acc: &Account) -> String {
    match site(&acc.url) {
        Some(s) => format!("site-{}", s.slug()),
        None => acc.id.clone(),
    }
}

/// Saldo de pontos do canal na Twitch ("" se não aparece).
const PONTOS_JS: &str = r#"(function(){try{var e=document.querySelector('[data-test-selector="copo-balance-string"]');return e?e.textContent.trim():''}catch(e){return ''}})()"#;

/// Na Kick o saldo não fica escrito na página: pede à API do site com a sessão
/// logada (o token fica no cookie `session_token`). O pedido é assíncrono, então
/// devolve o saldo do pedido anterior ("" na primeira vez ou se não deu).
fn pontos_kick_js(canal: &str) -> String {
    let canal = serde_json::to_string(canal).unwrap_or_default();
    format!(
        r#"(function(){{try{{var c={canal},k='__idleDeckPontos',a=window[k]||{{}},r=a.canal===c?a.saldo:'';
var t=(document.cookie.match(/(?:^|; )session_token=([^;]*)/)||[])[1],h={{'Accept':'application/json'}};
if(t)h['Authorization']='Bearer '+decodeURIComponent(t);
fetch('/api/v2/channels/'+encodeURIComponent(c)+'/points',{{credentials:'include',headers:h}})
.then(function(x){{return x.ok?x.json():null}})
.then(function(j){{var p=j&&(j.data&&j.data.points!=null?j.data.points:j.points);window[k]={{canal:c,saldo:typeof p==='number'&&p>=0?String(Math.floor(p)):''}}}})
.catch(function(){{}});return r}}catch(e){{return ''}}}})()"#
    )
}

const CHECK_EVERY: Duration = Duration::from_secs(120);
const PONTOS_EVERY: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(15);
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15";

/// O que a interface mostra de uma live.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Estado {
    pub id: String,
    /// "Twitch" ou "Kick".
    pub site: &'static str,
    /// `None`: ainda não conferiu (ou a checagem falhou).
    pub ao_vivo: Option<bool>,
    /// Saldo de pontos ("12,3 mil"); vazio se não deu para ler.
    pub pontos: String,
}

#[derive(Default)]
pub struct Lives(Mutex<HashMap<String, Estado>>);

impl Lives {
    pub fn forget(&self, id: &str) {
        self.0.lock().unwrap().remove(id);
    }
}

/// O que fazer com a página depois de uma checagem.
#[derive(Debug, PartialEq)]
enum Acao {
    Nada,
    /// Fecha a página (a live acabou e a conta pede).
    Fechar,
    /// Abre a página que foi fechada por estar offline.
    Abrir,
    /// Página aberta mostrando "offline": recarrega para o player começar.
    Recarregar,
}

/// `antes`: o que a checagem anterior viu. Só fecha quando a live acaba (ou na
/// primeira checagem), para respeitar quem abriu a página na mão.
fn decidir(acc: &Account, antes: Option<bool>, agora: bool) -> Acao {
    match (agora, acc.paused) {
        (true, true) if acc.offline_pausada => Acao::Abrir,
        (true, false) if antes == Some(false) => Acao::Recarregar,
        (false, false) if acc.offline_fechar && antes != Some(false) => Acao::Fechar,
        _ => Acao::Nada,
    }
}

async fn ao_vivo(cliente: &reqwest::Client, site: Site, canal: &str) -> Result<bool, String> {
    let base = |padrao: &str| match host_de_teste(site) {
        Some(h) => format!("http://{h}"),
        None => padrao.to_string(),
    };
    match site {
        Site::Twitch => {
            // A página do canal traz `"isLiveBroadcast":true` só quando está ao vivo.
            let url = format!("{}/{canal}", base("https://www.twitch.tv"));
            let resp = cliente.get(url).send().await.map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Twitch respondeu {}", resp.status()));
            }
            let html = resp.text().await.map_err(|e| e.to_string())?;
            Ok(html.contains("\"isLiveBroadcast\":true"))
        }
        Site::Kick => {
            let url = format!("{}/api/v2/channels/{canal}", base("https://kick.com"));
            let resp = cliente
                .get(url)
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| e.to_string())?;
            if !resp.status().is_success() {
                return Err(format!("Kick respondeu {}", resp.status()));
            }
            let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
            Ok(json["livestream"]["is_live"].as_bool().unwrap_or(false))
        }
    }
}

fn intervalo() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(s) = std::env::var("IDLE_DECK_LIVES_SEGUNDOS").ok().and_then(|s| s.parse().ok()) {
        return Duration::from_secs(s);
    }
    CHECK_EVERY
}

fn emitir(app: &AppHandle, estado: &Estado) {
    let _ = app.emit_to("toolbar", "live-status", estado.clone());
}

/// Uma rodada: confere cada live e abre ou fecha a página.
fn conferir(app: &AppHandle, cliente: &reqwest::Client) {
    let (contas, aviso): (Vec<(Account, Site, String, bool)>, bool) = {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().unwrap();
        let accounts = state.accounts.lock().unwrap();
        let contas = accounts
            .iter()
            .filter_map(|a| canal(&a.url).map(|(s, c)| (a.clone(), s, c, crate::abas::desativada(a, &settings))))
            .collect();
        (contas, settings.aviso_live)
    };
    for (acc, site, nome, grupo_desativado) in contas {
        let resultado = tauri::async_runtime::block_on(ao_vivo(cliente, site, &nome));
        #[cfg(debug_assertions)]
        eprintln!("[idle-deck] live {} ({nome}): {resultado:?}", acc.id);
        let lives = app.state::<Lives>();
        let antes = {
            let mut mapa = lives.0.lock().unwrap();
            let nova = !mapa.contains_key(&acc.id);
            let e = mapa.entry(acc.id.clone()).or_insert_with(|| Estado {
                id: acc.id.clone(),
                site: site.nome(),
                ..Default::default()
            });
            let antes = e.ao_vivo;
            let agora = resultado.as_ref().ok().copied();
            if agora != e.ao_vivo || nova {
                e.ao_vivo = agora;
                emitir(app, e);
            }
            antes
        };
        let Ok(agora) = resultado else { continue };
        let acao = decidir(&acc, antes, agora);
        // Só quando viu a live começar (offline antes): abrir o app com ela no ar não avisa.
        if aviso && agora && antes == Some(false) {
            let (titulo, corpo) = aviso_comecou(&acc, site, &acao, grupo_desativado);
            crate::monitor::avisar(app, &acc.id, &titulo, &corpo);
        }
        match acao {
            Acao::Nada => {}
            Acao::Fechar => {
                if pausar(app, &acc.id, true, false).is_ok() {
                    marcar_offline(app, &acc.id, true);
                }
            }
            // Grupo desativado: a live fica fechada até o grupo ser ativado.
            Acao::Abrir if grupo_desativado => {}
            Acao::Abrir => {
                marcar_offline(app, &acc.id, false);
                if let Err(e) = pausar(app, &acc.id, false, false) {
                    eprintln!("[idle-deck] não consegui abrir a live {}: {e}", acc.name);
                }
            }
            Acao::Recarregar => {
                if let Some(wv) = app.get_webview(&webview_label(&acc.id)) {
                    platform::hard_reload(&wv);
                }
            }
        }
    }
}

/// Título e texto do aviso de live que começou.
fn aviso_comecou(acc: &Account, site: Site, acao: &Acao, grupo_desativado: bool) -> (String, String) {
    let pagina = match acao {
        _ if grupo_desativado && acc.paused => "O grupo está desativado: a página continua fechada.",
        Acao::Abrir => "A página abriu sozinha para ganhar os pontos.",
        Acao::Recarregar => "A página recarregou para pegar a live.",
        _ if acc.paused => "A página está pausada: abra para assistir.",
        _ => "A página já está aberta.",
    };
    ("🔴 {name} está ao vivo".to_string(), format!("A live na {} começou. {pagina}", site.nome()))
}

/// Marca (ou desmarca) a conta como fechada por estar offline.
fn marcar_offline(app: &AppHandle, id: &str, offline: bool) {
    let state = app.state::<AppState>();
    let mut accounts = state.accounts.lock().unwrap();
    if let Some(acc) = accounts.iter_mut().find(|a| a.id == id) {
        if acc.offline_pausada != offline {
            acc.offline_pausada = offline;
            let _ = state.save(&accounts);
            drop(accounts);
            let _ = app.emit_to("toolbar", "accounts-changed", ());
        }
    }
}

/// Lê o saldo de pontos das lives abertas.
fn ler_pontos(app: &AppHandle) {
    let lives: Vec<(String, Site, String)> = {
        let state = app.state::<AppState>();
        let accounts = state.accounts.lock().unwrap();
        accounts
            .iter()
            .filter(|a| !a.paused)
            .filter_map(|a| canal(&a.url).map(|(s, c)| (a.id.clone(), s, c)))
            .collect()
    };
    for (id, site, canal) in lives {
        let Some(wv) = app.get_webview(&webview_label(&id)) else { continue };
        let js = match site {
            Site::Twitch => PONTOS_JS.to_string(),
            Site::Kick => pontos_kick_js(&canal),
        };
        let handle = app.clone();
        let _ = wv.eval_with_callback(js, move |json| {
            let lido: String = serde_json::from_str(&json).unwrap_or_default();
            // Vazio: o botão some com o chat escondido (Twitch), não logado ou o
            // canal sem pontos (Kick). Fica o último valor.
            let Some(pontos) = mostrar_pontos(site, &lido) else { return };
            handle.state::<crate::pontos::Pontos>().registrar(&id, &lido);
            let lives = handle.state::<Lives>();
            let mut mapa = lives.0.lock().unwrap();
            let e = mapa.entry(id.clone()).or_insert_with(|| Estado {
                id: id.clone(),
                site: site.nome(),
                ..Default::default()
            });
            if e.pontos != pontos {
                e.pontos = pontos;
                emitir(&handle, e);
            }
        });
    }
}

/// Como o cartão mostra o saldo lido: a Twitch já vem escrita ("12,3 mil"); a
/// Kick vem como número ("15234" → "15,2 mil").
fn mostrar_pontos(site: Site, lido: &str) -> Option<String> {
    let lido = lido.trim();
    if lido.is_empty() {
        return None;
    }
    match site {
        Site::Twitch => Some(lido.chars().take(20).collect()),
        Site::Kick => crate::pontos::valor(lido).map(|(v, _)| crate::pontos::texto(v)),
    }
}

pub fn start(app: AppHandle) {
    let handle = app.clone();
    thread::spawn(move || {
        crate::celular::instalar_cripto();
        let Ok(cliente) = reqwest::Client::builder().timeout(TIMEOUT).user_agent(UA).build() else { return };
        thread::sleep(Duration::from_secs(5));
        loop {
            conferir(&handle, &cliente);
            thread::sleep(intervalo());
        }
    });
    thread::spawn(move || loop {
        thread::sleep(PONTOS_EVERY);
        ler_pontos(&app);
    });
}

/// O que já se sabe das lives (a interface pede ao abrir).
#[tauri::command]
pub fn lives_estado(lives: tauri::State<'_, Lives>) -> Vec<Estado> {
    lives.0.lock().unwrap().values().cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conta(url: &str) -> Account {
        Account {
            id: "a".into(),
            name: "a".into(),
            url: url.into(),
            muted: false,
            zoom: 1.0,
            reload_hours: 0,
            paused: false,
            retake: String::new(),
            reload_mem_mb: 0,
            pause_at: String::new(),
            auto_paused: false,
            economia: 0,
            aba: String::new(),
            offline_fechar: false,
            offline_pausada: false,
            grupo_pausada: false,
            solta: false,
            janela: None,
        }
    }

    #[test]
    fn reconhece_o_canal() {
        assert_eq!(canal("https://www.twitch.tv/Gaules"), Some((Site::Twitch, "gaules".into())));
        assert_eq!(canal("https://twitch.tv/gaules/"), Some((Site::Twitch, "gaules".into())));
        assert_eq!(canal("https://m.twitch.tv/gaules?x=1"), Some((Site::Twitch, "gaules".into())));
        assert_eq!(canal("https://kick.com/xqc"), Some((Site::Kick, "xqc".into())));
        assert_eq!(canal("https://kick.com/meu-canal_2"), Some((Site::Kick, "meu-canal_2".into())));
        // Não é página de canal.
        assert_eq!(canal("https://www.twitch.tv/"), None);
        assert_eq!(canal("https://www.twitch.tv/directory"), None);
        assert_eq!(canal("https://www.twitch.tv/gaules/videos"), None);
        assert_eq!(canal("https://kick.com/browse"), None);
        assert_eq!(canal("https://pokeidle.io/gaules"), None);
        assert_eq!(canal("https://nottwitch.tv/gaules"), None);
    }

    #[test]
    fn sessao_por_site() {
        let mut a = conta("https://www.twitch.tv/gaules");
        assert_eq!(sessao(&a), "site-twitch");
        a.url = "https://twitch.tv/".into(); // até a página inicial usa o login da Twitch
        assert_eq!(sessao(&a), "site-twitch");
        a.url = "https://kick.com/xqc".into();
        assert_eq!(sessao(&a), "site-kick");
        a.url = "https://pokeidle.io/".into();
        assert_eq!(sessao(&a), "a");
    }

    #[test]
    fn fecha_quando_acaba_e_abre_quando_volta() {
        let mut a = conta("https://www.twitch.tv/gaules");
        // "manter aberta": nunca fecha.
        assert_eq!(decidir(&a, Some(true), false), Acao::Nada);

        a.offline_fechar = true;
        // Offline já na primeira checagem, ou a live acabou: fecha.
        assert_eq!(decidir(&a, None, false), Acao::Fechar);
        assert_eq!(decidir(&a, Some(true), false), Acao::Fechar);
        // Continua offline e alguém abriu na mão: deixa aberta.
        assert_eq!(decidir(&a, Some(false), false), Acao::Nada);

        // Fechada por estar offline e a live voltou: abre.
        a.paused = true;
        a.offline_pausada = true;
        assert_eq!(decidir(&a, Some(false), true), Acao::Abrir);
        // Pausada na mão (não pelo offline): não abre sozinha.
        a.offline_pausada = false;
        assert_eq!(decidir(&a, Some(false), true), Acao::Nada);

        // Aberta mostrando "offline" e a live começou: recarrega.
        a.paused = false;
        assert_eq!(decidir(&a, Some(false), true), Acao::Recarregar);
        assert_eq!(decidir(&a, Some(true), true), Acao::Nada);
    }

    #[test]
    fn pontos_no_cartao() {
        assert_eq!(mostrar_pontos(Site::Twitch, "12,3 mil").as_deref(), Some("12,3 mil"));
        assert_eq!(mostrar_pontos(Site::Kick, "15234").as_deref(), Some("15,2 mil"));
        assert_eq!(mostrar_pontos(Site::Kick, "850").as_deref(), Some("850"));
        assert_eq!(mostrar_pontos(Site::Kick, ""), None);
        assert_eq!(mostrar_pontos(Site::Kick, "abc"), None);
        assert_eq!(mostrar_pontos(Site::Twitch, " "), None);
    }

    #[test]
    fn pontos_da_kick_pedem_o_canal_certo() {
        let js = pontos_kick_js("gaules");
        assert!(js.contains(r#"var c="gaules""#));
        assert!(js.contains("/points"));
        assert!(js.contains("session_token"));
        // Nome estranho não quebra o script.
        assert!(pontos_kick_js(r#"a"b"#).contains(r#"var c="a\"b""#));
    }

    #[test]
    fn aviso_de_live_que_comecou() {
        let mut a = conta("https://www.twitch.tv/gaules");
        let (titulo, corpo) = aviso_comecou(&a, Site::Twitch, &Acao::Recarregar, false);
        assert_eq!(titulo, "🔴 {name} está ao vivo");
        assert_eq!(corpo, "A live na Twitch começou. A página recarregou para pegar a live.");
        a.paused = true;
        let (_, corpo) = aviso_comecou(&a, Site::Kick, &Acao::Abrir, false);
        assert_eq!(corpo, "A live na Kick começou. A página abriu sozinha para ganhar os pontos.");
        let (_, corpo) = aviso_comecou(&a, Site::Kick, &Acao::Abrir, true);
        assert!(corpo.ends_with("O grupo está desativado: a página continua fechada."));
        let (_, corpo) = aviso_comecou(&a, Site::Twitch, &Acao::Nada, false);
        assert!(corpo.ends_with("A página está pausada: abra para assistir."));
    }
}
