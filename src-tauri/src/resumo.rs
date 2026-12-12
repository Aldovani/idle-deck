//! Resumo diário no celular: num horário escolhido, uma mensagem com como cada
//! conta passou as últimas 24 h (tempo no ar, quedas, a maior delas) e como
//! está agora, e nas lives da Twitch quantos pontos de canal rendeu. Usa o mesmo
//! link dos avisos (`celular.rs`).
//!
//! Manda uma vez por dia: a data do último envio fica nas configurações, então
//! reabrir o app não repete. Se o app estava fechado no horário, manda ao abrir.

use std::{thread, time::Duration};

use chrono::{NaiveDateTime, NaiveTime};
use tauri::{AppHandle, Manager};

use crate::{disponibilidade::Disponibilidade, historico::Historico, pontos::Pontos, AppState};

const CONFERIR: Duration = Duration::from_secs(30);

/// "08:00" -> horário; "" ou inválido -> desligado.
pub fn parse(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

/// Já passou do horário de hoje e ainda não mandou hoje?
fn hora_de_mandar(horario: NaiveTime, agora: NaiveDateTime, enviado: &str) -> bool {
    agora.time() >= horario && enviado != agora.date().format("%Y-%m-%d").to_string()
}

/// "99,3%": nunca arredonda para 100% se houve tempo fora (como na barra).
fn porcentagem(ligada: u64, fora: u64) -> String {
    if fora == 0 {
        return "100%".into();
    }
    let v = ((1.0 - fora as f64 / ligada as f64) * 1000.0).floor() / 10.0;
    let v = v.min(99.9);
    if v.fract() == 0.0 {
        format!("{v:.0}%")
    } else {
        format!("{v:.1}%").replace('.', ",")
    }
}

/// Como uma conta passou o dia.
struct Dia<'a> {
    nome: &'a str,
    paused: bool,
    /// Por que está fechada, quando não foi na mão ("canal offline", "grupo desativado").
    fechada_por: Option<&'a str>,
    /// Segundos aberta e fora do ar nas últimas 24 h.
    ligada: u64,
    fora: u64,
    quedas: usize,
    /// Maior queda: duração e motivo (status).
    maior: Option<(Duration, &'a str)>,
    /// Status agora.
    agora: Option<&'a str>,
}

fn linha(d: &Dia) -> String {
    if d.paused {
        return match d.fechada_por {
            Some(motivo) => format!("⏸ {}: fechada, {motivo}", d.nome),
            None => format!("⏸ {}: pausada", d.nome),
        };
    }
    // A pior entre o dia (até 5% fora é amarelo) e o status de agora.
    let pelo_dia = match () {
        _ if d.ligada == 0 => "⚪",
        _ if d.fora == 0 => "🟢",
        _ if d.fora * 20 <= d.ligada => "🟡",
        _ => "🔴",
    };
    let agora = match d.agora {
        Some(s) if s != "ok" && s != "loading" => crate::status_label(Some(s)).0,
        _ => "⚪",
    };
    let peso = |b: &str| ["⚪", "🟢", "🟡", "🔴"].iter().position(|x| *x == b).unwrap_or(0);
    let bolinha = if peso(agora) > peso(pelo_dia) { agora } else { pelo_dia };
    let mut l = format!("{bolinha} {}: ", d.nome);
    if d.ligada == 0 {
        l.push_str("sem dados ainda");
    } else {
        l.push_str(&format!("{} no ar", porcentagem(d.ligada, d.fora)));
    }
    match d.quedas {
        0 => l.push_str(", sem quedas"),
        n => {
            l.push_str(&format!(", {n} {}", if n == 1 { "queda" } else { "quedas" }));
            if let Some((dur, motivo)) = d.maior {
                let (_, texto) = crate::status_label(Some(motivo));
                let qual = if n == 1 { "" } else { "a maior: " };
                l.push_str(&format!(" ({qual}{}, {texto})", crate::monitor::fmt_duration(dur)));
            }
        }
    }
    if let Some(s) = d.agora.filter(|s| *s != "ok" && *s != "loading") {
        l.push_str(&format!(". Agora: {}", crate::status_label(Some(s)).1));
    }
    l
}

/// Título e corpo do resumo de todas as contas.
pub fn montar(app: &AppHandle) -> (String, String) {
    let contas: Vec<(String, String, bool, Option<&str>)> = app
        .state::<AppState>()
        .accounts
        .lock()
        .unwrap()
        .iter()
        .map(|a| {
            let por = if a.grupo_pausada {
                Some("grupo desativado")
            } else if a.offline_pausada {
                Some("canal offline")
            } else {
                None
            };
            (a.id.clone(), a.name.clone(), a.paused, por)
        })
        .collect();
    let disp = app.state::<Disponibilidade>();
    let hist = app.state::<Historico>();
    let pontos = app.state::<Pontos>();
    let linhas: Vec<String> = contas
        .iter()
        .map(|(id, nome, paused, por)| {
            let r = disp.resumo(id);
            let (quedas, maior) = hist.dia(id);
            let l = linha(&Dia {
                nome,
                paused: *paused,
                fechada_por: *por,
                ligada: r.ligada_24h,
                fora: r.fora_24h,
                quedas,
                maior: maior.as_ref().map(|(ms, s)| (Duration::from_millis(*ms), s.as_str())),
                agora: crate::status_atual(app, id),
            });
            match pontos.dia(id) {
                Some(p) => format!("{l} · {}", p.texto()),
                None => l,
            }
        })
        .collect();
    let corpo = if linhas.is_empty() { "Nenhuma conta.".into() } else { linhas.join("\n") };
    ("Idle Deck: resumo das últimas 24 h".into(), corpo)
}

/// Confere o horário a cada [`CONFERIR`] e manda o resumo uma vez por dia.
pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(CONFERIR);
        let state = app.state::<AppState>();
        let (horario, enviado, link) = {
            let s = state.settings.lock().unwrap();
            (parse(&s.resumo_hora), s.resumo_enviado.clone(), s.celular.clone())
        };
        let Some(horario) = horario else { continue };
        if link.is_empty() {
            continue;
        }
        let agora = chrono::Local::now().naive_local();
        if !hora_de_mandar(horario, agora, &enviado) {
            continue;
        }
        {
            let mut s = state.settings.lock().unwrap();
            s.resumo_enviado = agora.date().format("%Y-%m-%d").to_string();
            let _ = state.save_settings(&s);
        }
        let (titulo, corpo) = montar(&app);
        crate::celular::enviar(&app, &titulo, &corpo);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quando(d: u32, h: u32, m: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn manda_uma_vez_por_dia_depois_do_horario() {
        let h = parse("08:00").unwrap();
        assert!(!hora_de_mandar(h, quando(10, 7, 59), ""));
        assert!(hora_de_mandar(h, quando(10, 8, 0), ""));
        assert!(!hora_de_mandar(h, quando(10, 8, 1), "2026-12-10"));
        // App fechado às 8h: manda quando abrir, ainda no mesmo dia.
        assert!(hora_de_mandar(h, quando(10, 15, 0), "2026-12-09"));
        assert!(!hora_de_mandar(h, quando(11, 7, 0), "2026-12-10"));
        assert!(parse("").is_none() && parse("25:00").is_none());
    }

    #[test]
    fn porcentagem_como_na_barra() {
        assert_eq!(porcentagem(3600, 0), "100%");
        assert_eq!(porcentagem(3600, 36), "99%");
        assert_eq!(porcentagem(86400, 600), "99,3%");
        assert_eq!(porcentagem(100000, 1), "99,9%");
    }

    fn dia<'a>(nome: &'a str) -> Dia<'a> {
        Dia { nome, paused: false, fechada_por: None, ligada: 86400, fora: 0, quedas: 0, maior: None, agora: Some("ok") }
    }

    #[test]
    fn linhas_do_resumo() {
        assert_eq!(linha(&dia("Principal")), "🟢 Principal: 100% no ar, sem quedas");
        let d = Dia { fora: 600, quedas: 3, maior: Some((Duration::from_secs(420), "retrying")), ..dia("Conta 2") };
        assert_eq!(
            linha(&d),
            "🟡 Conta 2: 99,3% no ar, 3 quedas (a maior: 7 min, sem conexão, tentando de novo)"
        );
        let d = Dia { fora: 30000, quedas: 1, maior: Some((Duration::from_secs(30000), "taken")), agora: Some("taken"), ..dia("Conta 3") };
        assert_eq!(
            linha(&d),
            "🔴 Conta 3: 65,2% no ar, 1 queda (8h20, aberta em outro lugar). Agora: aberta em outro lugar"
        );
        assert_eq!(linha(&Dia { paused: true, ..dia("Dorme") }), "⏸ Dorme: pausada");
        let d = Dia { paused: true, fechada_por: Some("canal offline"), ..dia("Gaules") };
        assert_eq!(linha(&d), "⏸ Gaules: fechada, canal offline");
        // Fora agora, mas o dia foi bom: amarelo; dia ruim e tentando voltar: vermelho.
        let d = Dia { agora: Some("retrying"), ..dia("A") };
        assert!(linha(&d).starts_with("🟡 A: 100% no ar"));
        let d = Dia { ligada: 30, fora: 30, quedas: 1, agora: Some("retrying"), ..dia("B") };
        assert!(linha(&d).starts_with("🔴 B: 0% no ar"));
        assert_eq!(linha(&Dia { ligada: 0, agora: None, ..dia("Nova") }), "⚪ Nova: sem dados ainda, sem quedas");
    }
}
