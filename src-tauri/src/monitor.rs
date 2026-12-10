//! Acompanha a saúde de cada conta e avisa por notificação do sistema.
//!
//! - Conta fora do ar (sem conexão, crash, travada) por mais de 2 minutos -> aviso
//! - Conta que voltou depois de um aviso -> aviso "voltou"
//! - 3 quedas (crash/travamento) em 10 minutos -> aviso de queda repetida (no máximo 1 a cada 30 min)

use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

const CHECK_EVERY: Duration = Duration::from_secs(15);
const CRASH_WINDOW: Duration = Duration::from_secs(10 * 60);
const CRASH_LOOP_COUNT: usize = 3;
const CRASH_LOOP_COOLDOWN: Duration = Duration::from_secs(30 * 60);

/// Quanto tempo fora do ar antes de avisar. Em desenvolvimento dá para
/// encurtar com `IDLE_DECK_ALERT_AFTER_SECS` (para testar).
fn alert_after() -> Duration {
    #[cfg(debug_assertions)]
    if let Some(secs) = std::env::var("IDLE_DECK_ALERT_AFTER_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_secs(secs);
    }
    Duration::from_secs(120)
}

#[derive(Default)]
struct Health {
    down_since: Option<Instant>,
    detail: Option<String>,
    notified_down: bool,
    crashes: VecDeque<Instant>,
    last_loop_alert: Option<Instant>,
}

#[derive(Default)]
pub struct Monitor {
    health: Mutex<HashMap<String, Health>>,
}

/// Aviso pendente: (id da conta, título com `{name}`, corpo).
type Alert = (String, String, String);

fn fmt_duration(d: Duration) -> String {
    let mins = d.as_secs() / 60;
    match mins {
        0 => format!("{}s", d.as_secs()),
        1..=59 => format!("{mins} min"),
        _ => format!("{}h{:02}", mins / 60, mins % 60),
    }
}

impl Monitor {
    /// Registra uma mudança de status de uma conta (chamado a cada `emit_status`).
    pub fn record(&self, app: &AppHandle, id: &str, status: &str, detail: Option<&str>) {
        let mut alerts: Vec<Alert> = Vec::new();
        {
            let mut map = self.health.lock().unwrap();
            let h = map.entry(id.to_string()).or_default();
            let now = Instant::now();
            match status {
                "ok" => {
                    let since = h.down_since.take();
                    h.detail = None;
                    if std::mem::take(&mut h.notified_down) {
                        let away = since.map(|s| fmt_duration(s.elapsed())).unwrap_or_default();
                        alerts.push((
                            id.to_string(),
                            "{name} voltou".into(),
                            format!("A conta está rodando de novo depois de {away} fora do ar."),
                        ));
                    }
                }
                "loading" => {} // carregando não muda o estado de queda
                _ => {
                    h.down_since.get_or_insert(now);
                    h.detail = detail.map(str::to_string);
                    if matches!(status, "crashed" | "frozen") {
                        h.crashes.push_back(now);
                        while h.crashes.front().is_some_and(|t| now - *t > CRASH_WINDOW) {
                            h.crashes.pop_front();
                        }
                        let cooled = h.last_loop_alert.is_none_or(|t| now - t > CRASH_LOOP_COOLDOWN);
                        if h.crashes.len() >= CRASH_LOOP_COUNT && cooled {
                            h.last_loop_alert = Some(now);
                            alerts.push((
                                id.to_string(),
                                "{name} está caindo repetidamente".into(),
                                format!(
                                    "{} quedas nos últimos 10 minutos. Último motivo: {}.",
                                    h.crashes.len(),
                                    detail.unwrap_or("desconhecido")
                                ),
                            ));
                        }
                    }
                }
            }
        }
        send(app, alerts);
    }

    pub fn forget(&self, id: &str) {
        self.health.lock().unwrap().remove(id);
    }

    /// Avisa sobre contas que estão fora do ar há mais tempo que o limite.
    fn check(&self, app: &AppHandle) {
        let limit = alert_after();
        let mut alerts: Vec<Alert> = Vec::new();
        {
            let mut map = self.health.lock().unwrap();
            for (id, h) in map.iter_mut() {
                let Some(since) = h.down_since else { continue };
                if h.notified_down || since.elapsed() < limit {
                    continue;
                }
                h.notified_down = true;
                let why = h.detail.as_deref().unwrap_or("motivo desconhecido");
                alerts.push((
                    id.clone(),
                    "{name} está fora do ar".into(),
                    format!(
                        "Há {}: {why}. O Idle Deck continua tentando sozinho.",
                        fmt_duration(since.elapsed())
                    ),
                ));
            }
        }
        send(app, alerts);
    }
}

/// Envia os avisos (fora do lock do monitor), se as notificações estiverem ligadas.
fn send(app: &AppHandle, alerts: Vec<Alert>) {
    if alerts.is_empty() {
        return;
    }
    let state = app.state::<AppState>();
    if !state.settings.lock().unwrap().notifications {
        return;
    }
    for (id, title, body) in alerts {
        let name = state
            .accounts
            .lock()
            .unwrap()
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone());
        let Some(name) = name else { continue }; // conta removida
        notify(app, &title.replace("{name}", &name), &body);
    }
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        eprintln!("[idle-deck] falha ao mostrar notificação: {e}");
    }
}

/// Inicia a checagem periódica.
pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(CHECK_EVERY);
        app.state::<Monitor>().check(&app);
    });
}
