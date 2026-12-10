//! Pausa programada: cada conta pode dormir num horário (ex.: das 23:00 às 07:00)
//! e acordar sozinha no fim dele.
//!
//! A configuração é um texto no `accounts.json`: `""` (sem pausa) ou
//! `"23:00-07:00"` (pode virar a meia-noite).
//!
//! O app reage às mudanças de horário, não ao estado: quem acorda a conta na mão
//! no meio do horário não a vê dormir de novo até o próximo. E no fim do horário
//! só acorda a conta que foi pausada pelo horário (`auto_paused`), nunca a que o
//! jogador pausou.

use std::{collections::HashMap, sync::Mutex, thread, time::Duration};

use chrono::{NaiveTime, Timelike};
use tauri::{AppHandle, Manager};

use crate::AppState;

const CHECK_EVERY: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Janela {
    pub de: NaiveTime,
    pub ate: NaiveTime,
}

/// Lê a configuração: `Some(None)` sem pausa, `None` se o texto não é válido.
pub fn parse(s: &str) -> Option<Option<Janela>> {
    let s = s.trim();
    if s.is_empty() {
        return Some(None);
    }
    let (de, ate) = s.split_once('-')?;
    let de = NaiveTime::parse_from_str(de.trim(), "%H:%M").ok()?;
    let ate = NaiveTime::parse_from_str(ate.trim(), "%H:%M").ok()?;
    (de != ate).then_some(Some(Janela { de, ate }))
}

/// Texto canônico (o que é salvo).
pub fn texto(j: Option<Janela>) -> String {
    let hm = |t: NaiveTime| format!("{:02}:{:02}", t.hour(), t.minute());
    j.map(|j| format!("{}-{}", hm(j.de), hm(j.ate))).unwrap_or_default()
}

impl Janela {
    pub fn contem(&self, t: NaiveTime) -> bool {
        if self.de < self.ate {
            self.de <= t && t < self.ate
        } else {
            // Vira a meia-noite.
            t >= self.de || t < self.ate
        }
    }
}

#[derive(Debug, PartialEq)]
enum Acao {
    Pausar,
    Acordar,
}

/// Se cada conta estava dentro do horário na última checagem.
#[derive(Default)]
pub struct Pausa {
    dentro: Mutex<HashMap<String, bool>>,
}

/// Estado de uma conta para a decisão.
struct Conta<'a> {
    id: &'a str,
    janela: Option<Janela>,
    paused: bool,
    auto_paused: bool,
}

impl Pausa {
    fn decidir(&self, contas: &[Conta], agora: NaiveTime) -> Vec<(String, Acao)> {
        let mut dentro = self.dentro.lock().unwrap();
        dentro.retain(|id, _| contas.iter().any(|c| c.id == id));
        let mut acoes = Vec::new();
        for c in contas {
            let agora_dentro = c.janela.is_some_and(|j| j.contem(agora));
            // Primeira checagem (app abrindo): conta como "estava fora", então
            // abrir o app no meio do horário já põe a conta para dormir.
            let antes = dentro.insert(c.id.to_string(), agora_dentro).unwrap_or(false);
            if agora_dentro && !antes && !c.paused {
                acoes.push((c.id.to_string(), Acao::Pausar));
            } else if !agora_dentro && c.paused && c.auto_paused {
                // Fim do horário (ou horário apagado/mudado): acorda quem ele pausou.
                acoes.push((c.id.to_string(), Acao::Acordar));
            }
        }
        acoes
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || loop {
        // Espera primeiro: na abertura as contas ainda estão sendo criadas.
        thread::sleep(CHECK_EVERY);
        let contas: Vec<(String, Option<Janela>, bool, bool)> = app
            .state::<AppState>()
            .accounts
            .lock()
            .unwrap()
            .iter()
            .map(|a| (a.id.clone(), parse(&a.pause_at).flatten(), a.paused, a.auto_paused))
            .collect();
        let contas: Vec<Conta> = contas
            .iter()
            .map(|(id, janela, paused, auto_paused)| Conta {
                id,
                janela: *janela,
                paused: *paused,
                auto_paused: *auto_paused,
            })
            .collect();
        let agora = chrono::Local::now().time();
        for (id, acao) in app.state::<Pausa>().decidir(&contas, agora) {
            #[cfg(debug_assertions)]
            eprintln!("[idle-deck] conta {id}: pausa programada -> {acao:?}");
            if let Err(e) = crate::pausar(&app, &id, acao == Acao::Pausar, true) {
                eprintln!("[idle-deck] conta {id}: pausa programada falhou: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn conta(janela: &str, paused: bool, auto_paused: bool) -> (Option<Janela>, bool, bool) {
        (parse(janela).unwrap(), paused, auto_paused)
    }

    fn decidir(p: &Pausa, c: (Option<Janela>, bool, bool), agora: NaiveTime) -> Option<Acao> {
        let contas = [Conta { id: "a", janela: c.0, paused: c.1, auto_paused: c.2 }];
        p.decidir(&contas, agora).pop().map(|(_, a)| a)
    }

    #[test]
    fn le_e_escreve_a_configuracao() {
        assert_eq!(parse(""), Some(None));
        assert_eq!(parse("23:00-07:00"), Some(Some(Janela { de: t(23, 0), ate: t(7, 0) })));
        assert_eq!(parse("7:00-7:00"), None);
        assert_eq!(parse("23:00"), None);
        assert_eq!(parse("25:00-07:00"), None);
        for s in ["", "23:00-07:00", "01:30-05:45"] {
            assert_eq!(texto(parse(s).unwrap()), s);
        }
    }

    #[test]
    fn horario_que_vira_a_meia_noite() {
        let j = parse("23:00-07:00").unwrap().unwrap();
        assert!(j.contem(t(23, 0)) && j.contem(t(2, 0)) && j.contem(t(6, 59)));
        assert!(!j.contem(t(7, 0)) && !j.contem(t(12, 0)) && !j.contem(t(22, 59)));
        let j = parse("13:00-15:00").unwrap().unwrap();
        assert!(j.contem(t(13, 0)) && j.contem(t(14, 59)));
        assert!(!j.contem(t(15, 0)) && !j.contem(t(12, 59)));
    }

    #[test]
    fn dorme_no_comeco_e_acorda_no_fim() {
        let p = Pausa::default();
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(22, 59)), None);
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(23, 0)), Some(Acao::Pausar));
        assert_eq!(decidir(&p, conta("23:00-07:00", true, true), t(3, 0)), None);
        assert_eq!(decidir(&p, conta("23:00-07:00", true, true), t(7, 0)), Some(Acao::Acordar));
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(7, 1)), None);
    }

    #[test]
    fn abrir_o_app_no_meio_do_horario_ja_pausa() {
        let p = Pausa::default();
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(3, 0)), Some(Acao::Pausar));
    }

    #[test]
    fn acordada_na_mao_nao_dorme_de_novo_ate_o_proximo_horario() {
        let p = Pausa::default();
        decidir(&p, conta("23:00-07:00", false, false), t(23, 0));
        // O jogador acordou à 1:00 (acordar na mão zera o auto_paused).
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(1, 0)), None);
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(7, 0)), None);
        // Na noite seguinte dorme de novo.
        assert_eq!(decidir(&p, conta("23:00-07:00", false, false), t(23, 0)), Some(Acao::Pausar));
    }

    #[test]
    fn pausada_pelo_jogador_nao_acorda_no_fim() {
        let p = Pausa::default();
        decidir(&p, conta("23:00-07:00", true, false), t(23, 0));
        assert_eq!(decidir(&p, conta("23:00-07:00", true, false), t(7, 0)), None);
    }

    #[test]
    fn apagar_o_horario_acorda_quem_ele_pausou() {
        let p = Pausa::default();
        decidir(&p, conta("23:00-07:00", false, false), t(23, 0));
        assert_eq!(decidir(&p, conta("", true, true), t(23, 30)), Some(Acao::Acordar));
    }
}
