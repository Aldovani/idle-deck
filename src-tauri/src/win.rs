//! Recuperação automática no Windows (WebView2).
//!
//! - Cada conta usa um *perfil* WebView2 próprio (login separado), todos no mesmo
//!   processo de navegador, o que economiza memória.
//! - Opções do Chromium desligam a desaceleração em segundo plano e a detecção
//!   de janela coberta/minimizada.
//! - Watchdog por conta:
//!   - falha de rede ao navegar -> página "sem conexão" e novas tentativas com espera crescente
//!   - processo da página morreu -> recarrega
//!   - página travada por ~60s -> recria o webview da conta
//!   - processo do navegador morreu -> reinicia o app (todas as views morreram junto)

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::SeqCst},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

use tauri::{webview::PlatformWebview, AppHandle, Manager, Webview};
use webview2_com::{
    take_pwstr, ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, ProcessFailedEventHandler,
};
use windows_core::{Interface, BOOL, HSTRING, PWSTR};

use crate::{emit_status, offline_page, webview_label};

/// Argumentos do Chromium para todas as views (têm que ser iguais para views que
/// compartilham o mesmo navegador). Os três primeiros `disable-features` são os
/// padrões do Tauri; o resto impede que páginas em segundo plano sejam desaceleradas.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
--disable-background-timer-throttling \
--disable-renderer-backgrounding \
--disable-backgrounding-occluded-windows";

const HEALTH_INTERVAL: Duration = Duration::from_secs(10);
const FROZEN_STRIKES: u32 = 6;
const CRASH_RELOAD_DELAY: Duration = Duration::from_secs(2);

const ERR_IDLE: u8 = 0;
const ERR_REQUESTED: u8 = 1;
const ERR_LOADING: u8 = 2;

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((5u64 << attempt.min(5)).min(120))
}

/// Identificador de perfil WebView2 estável para cada conta.
pub fn profile_id(account_id: &str) -> [u8; 16] {
    let fnv = |seed: u64| {
        account_id
            .bytes()
            .fold(seed, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
    };
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&fnv(0xcbf2_9ce4_8422_2325).to_be_bytes());
    out[8..].copy_from_slice(&fnv(0x8422_2325_cbf2_9ce4).to_be_bytes());
    out
}

/// Estado do watchdog de uma conta (compartilhado entre a UI e a thread de checagem).
#[derive(Default)]
struct Watch {
    alive: AtomicBool,
    attempts: AtomicU32,
    error_page: AtomicU8,
    /// Incrementado a cada recarga agendada; uma recarga só executa se ainda for a mais recente.
    retry_gen: AtomicU64,
    waiting_ping: AtomicBool,
    strikes: AtomicU32,
    last_uri: Mutex<String>,
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Watch>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, Arc<Watch>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

/// Para o watchdog de uma conta (ao remover a conta).
pub fn detach(id: &str) {
    if let Some(w) = registry().lock().unwrap().remove(id) {
        w.alive.store(false, SeqCst);
    }
}

fn core(pw: &PlatformWebview) -> Option<ICoreWebView2> {
    unsafe { pw.controller().CoreWebView2().ok() }
}

/// Executa `f` no webview da conta depois de `delay`, na thread da interface.
fn later(
    app: &AppHandle,
    id: &str,
    delay: Duration,
    f: impl FnOnce(&ICoreWebView2) + Send + 'static,
) {
    let app = app.clone();
    let label = webview_label(id);
    thread::spawn(move || {
        thread::sleep(delay);
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.with_webview(move |pw| {
                if let Some(core) = core(&pw) {
                    f(&core)
                }
            });
        }
    });
}

fn schedule_reload(app: &AppHandle, id: &str, watch: &Arc<Watch>, delay: Duration, uri: Option<String>) {
    let gen = watch.retry_gen.fetch_add(1, SeqCst) + 1;
    let watch = watch.clone();
    later(app, id, delay, move |core| unsafe {
        if !watch.alive.load(SeqCst) || watch.retry_gen.load(SeqCst) != gen {
            return; // conta removida/recriada ou o usuário já navegou
        }
        match uri.as_deref() {
            Some(uri) if !uri.is_empty() => {
                let _ = core.Navigate(&HSTRING::from(uri));
            }
            _ => {
                let _ = core.Reload();
            }
        }
    });
}

/// O processo do navegador morreu: todas as views morreram junto. Reinicia o app uma vez.
fn restart_app(app: &AppHandle) {
    static RESTARTING: AtomicBool = AtomicBool::new(false);
    if RESTARTING.swap(true, SeqCst) {
        return;
    }
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));
        app.restart();
    });
}

fn describe(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> String {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "Não foi possível encontrar o servidor (DNS)".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "Não foi possível conectar ao servidor".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "Sem conexão com a internet".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "O servidor demorou demais para responder".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "A conexão foi interrompida".into(),
        other => format!("Falha ao carregar (código {})", other.0),
    }
}

pub fn set_muted(webview: &Webview, muted: bool) {
    let _ = webview.with_webview(move |pw| unsafe {
        if let Some(c8) = core(&pw).and_then(|c| c.cast::<ICoreWebView2_8>().ok()) {
            let _ = c8.SetIsMuted(muted);
        }
    });
}

pub fn hard_reload(webview: &Webview) {
    let _ = webview.with_webview(|pw| unsafe {
        if let Some(core) = core(&pw) {
            let _ = core.Reload();
        }
    });
}

/// Para a barra de controle: recarrega se o processo dela morrer.
pub fn reload_on_crash(webview: &Webview) {
    let app = webview.app_handle().clone();
    let _ = webview.with_webview(move |pw| unsafe {
        let Some(core) = core(&pw) else { return };
        let mut token = 0i64;
        let _ = core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    restart_app(&app);
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    let _ = sender.Reload();
                }
                Ok(())
            })),
            &mut token,
        );
    });
}

pub fn attach_watchdog(app: AppHandle, webview: &Webview, id: String, muted: bool) {
    let watch = Arc::new(Watch::default());
    watch.alive.store(true, SeqCst);
    if let Some(old) = registry().lock().unwrap().insert(id.clone(), watch.clone()) {
        old.alive.store(false, SeqCst); // view anterior desta conta (recriada)
    }

    {
        let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
        let _ = webview.with_webview(move |pw| unsafe {
            let Some(core) = core(&pw) else { return };
            if let Ok(c8) = core.cast::<ICoreWebView2_8>() {
                let _ = c8.SetIsMuted(muted);
            }
            let mut token = 0i64;

            // Início de navegação.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                        // Nossa página de erro: não mexe no estado das novas tentativas.
                        if watch.error_page.load(SeqCst) == ERR_REQUESTED {
                            watch.error_page.store(ERR_LOADING, SeqCst);
                            return Ok(());
                        }
                        // Uma navegação nova substitui qualquer recarga agendada.
                        watch.retry_gen.fetch_add(1, SeqCst);
                        if let Some(args) = args {
                            let mut uri = PWSTR::null();
                            if args.Uri(&mut uri).is_ok() {
                                *watch.last_uri.lock().unwrap() = take_pwstr(uri);
                            }
                        }
                        emit_status(&app, &id, "loading", None);
                        Ok(())
                    })),
                    &mut token,
                );
            }

            // Fim de navegação: sucesso ou falha de rede.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_NavigationCompleted(
                    &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                        if watch.error_page.load(SeqCst) == ERR_LOADING {
                            watch.error_page.store(ERR_IDLE, SeqCst);
                            return Ok(());
                        }
                        let mut ok = BOOL(0);
                        args.IsSuccess(&mut ok)?;
                        if ok.as_bool() {
                            watch.attempts.store(0, SeqCst);
                            emit_status(&app, &id, "ok", None);
                            return Ok(());
                        }
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        args.WebErrorStatus(&mut status)?;
                        if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                            return Ok(()); // navegou para outra página
                        }
                        let delay = retry_delay(watch.attempts.fetch_add(1, SeqCst));
                        let reason = describe(status);
                        emit_status(
                            &app,
                            &id,
                            "retrying",
                            Some(format!("{reason} (nova tentativa em {}s)", delay.as_secs())),
                        );
                        let uri = watch.last_uri.lock().unwrap().clone();
                        watch.error_page.store(ERR_REQUESTED, SeqCst);
                        let _ = sender.NavigateToString(&HSTRING::from(offline_page(&reason, delay)));
                        schedule_reload(&app, &id, &watch, delay, Some(uri));
                        Ok(())
                    })),
                    &mut token,
                );
            }

            // Processo morreu ou travou.
            {
                let (app, id, watch) = (app.clone(), id.clone(), watch.clone());
                let _ = core.add_ProcessFailed(
                    &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        args.ProcessFailedKind(&mut kind)?;
                        match kind {
                            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                                emit_status(&app, &id, "crashed", Some("navegador interno fechou, reiniciando o app".into()));
                                restart_app(&app);
                            }
                            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                            | COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => {
                                emit_status(&app, &id, "crashed", Some("processo da página travou".into()));
                                schedule_reload(&app, &id, &watch, CRASH_RELOAD_DELAY, None);
                            }
                            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
                                emit_status(&app, &id, "frozen", Some("página travada, recriando".into()));
                                watch.alive.store(false, SeqCst);
                                let (app, id) = (app.clone(), id.clone());
                                thread::spawn(move || crate::respawn_account(&app, &id));
                            }
                            _ => {} // GPU e utilitários: o WebView2 se recupera sozinho
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
        });
    }

    // Travamento: ping de JavaScript a cada 10s; sem resposta por ~60s, recria a view.
    thread::spawn(move || {
        let label = webview_label(&id);
        loop {
            thread::sleep(HEALTH_INTERVAL);
            if !watch.alive.load(SeqCst) {
                break;
            }
            if watch.waiting_ping.load(SeqCst) {
                if watch.strikes.fetch_add(1, SeqCst) + 1 >= FROZEN_STRIKES {
                    emit_status(&app, &id, "frozen", Some("página travada, recriando".into()));
                    watch.alive.store(false, SeqCst);
                    crate::respawn_account(&app, &id);
                    break;
                }
                continue;
            }
            let Some(wv) = app.get_webview(&label) else { continue };
            watch.waiting_ping.store(true, SeqCst);
            let w = watch.clone();
            let _ = wv.with_webview(move |pw| unsafe {
                let Some(core) = core(&pw) else { return };
                // Qualquer resposta (até erro) prova que o processo está vivo.
                let _ = core.ExecuteScript(
                    &HSTRING::from("1"),
                    &ExecuteScriptCompletedHandler::create(Box::new(move |_, _| {
                        w.waiting_ping.store(false, SeqCst);
                        w.strikes.store(0, SeqCst);
                        Ok(())
                    })),
                );
            });
        }
    });
}
