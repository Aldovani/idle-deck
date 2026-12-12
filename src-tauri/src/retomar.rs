//! Retomar sozinha uma conta aberta em outro lugar.
//!
//! Por padrão a conta tomada fica parada até o jogador clicar em ↻ (para não
//! brigar com o outro aparelho). Cada conta pode escolher voltar sozinha depois
//! de algumas horas ou num horário (ex.: de madrugada, quando o celular já
//! largou o jogo). Se o outro aparelho tomar de novo, o prazo recomeça.
//!
//! A configuração é um texto no `accounts.json`: `""` (nunca), `"4h"` (depois de
//! 4 horas) ou `"23:30"` (no próximo 23:30).

use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};

/// Horas oferecidas em "depois de N horas".
pub const HORAS: &[u32] = &[1, 2, 4, 8, 12];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Retomar {
    Nunca,
    Depois(u32),
    As(NaiveTime),
}

/// Lê a configuração; `None` se o texto não é válido.
pub fn parse(s: &str) -> Option<Retomar> {
    let s = s.trim();
    if s.is_empty() {
        return Some(Retomar::Nunca);
    }
    if let Some(h) = s.strip_suffix('h') {
        let h: u32 = h.parse().ok()?;
        return HORAS.contains(&h).then_some(Retomar::Depois(h));
    }
    let t = NaiveTime::parse_from_str(s, "%H:%M").ok()?;
    Some(Retomar::As(t))
}

/// Texto canônico da configuração (o que é salvo).
pub fn texto(r: Retomar) -> String {
    match r {
        Retomar::Nunca => String::new(),
        Retomar::Depois(h) => format!("{h}h"),
        Retomar::As(t) => format!("{:02}:{:02}", t.hour(), t.minute()),
    }
}

/// Duração de "1 hora" (encurtável em desenvolvimento, ver `schedule::hour`).
fn hora() -> Duration {
    Duration::from_std(crate::schedule::hour()).unwrap_or(Duration::hours(1))
}

/// Quando retomar uma conta tomada desde `desde` (horário local).
pub fn prazo(r: Retomar, desde: NaiveDateTime) -> Option<NaiveDateTime> {
    match r {
        Retomar::Nunca => None,
        Retomar::Depois(h) => Some(desde + hora() * h as i32),
        Retomar::As(t) => {
            let hoje = desde.date().and_time(t);
            Some(if hoje > desde { hoje } else { hoje + Duration::days(1) })
        }
    }
}

/// "às 23:30", "amanhã às 07:00" (relativo a `agora`).
pub fn quando(prazo: NaiveDateTime, agora: NaiveDateTime) -> String {
    let hhmm = format!("{:02}:{:02}", prazo.hour(), prazo.minute());
    match (prazo.date() - agora.date()).num_days() {
        d if d <= 0 => format!("às {hhmm}"),
        1 => format!("amanhã às {hhmm}"),
        _ => format!("em {} às {hhmm}", prazo.format("%d/%m")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn dt(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn le_e_escreve_a_configuracao() {
        assert_eq!(parse(""), Some(Retomar::Nunca));
        assert_eq!(parse("4h"), Some(Retomar::Depois(4)));
        assert_eq!(parse("3h"), None);
        assert_eq!(parse("7:05"), Some(Retomar::As(NaiveTime::from_hms_opt(7, 5, 0).unwrap())));
        assert_eq!(parse("25:00"), None);
        assert_eq!(parse("tarde"), None);
        for s in ["", "1h", "12h", "07:05", "23:30"] {
            assert_eq!(texto(parse(s).unwrap()), s);
        }
    }

    #[test]
    fn prazo_depois_de_horas_e_no_horario() {
        assert_eq!(prazo(Retomar::Nunca, dt(10, 14, 0)), None);
        assert_eq!(prazo(Retomar::Depois(4), dt(10, 22, 15)), Some(dt(11, 2, 15)));
        let t = |h, m| Retomar::As(NaiveTime::from_hms_opt(h, m, 0).unwrap());
        // Ainda dá hoje.
        assert_eq!(prazo(t(23, 30), dt(10, 14, 0)), Some(dt(10, 23, 30)));
        // Já passou (ou é agora): amanhã.
        assert_eq!(prazo(t(7, 0), dt(10, 14, 0)), Some(dt(11, 7, 0)));
        assert_eq!(prazo(t(14, 0), dt(10, 14, 0)), Some(dt(11, 14, 0)));
    }

    #[test]
    fn descreve_quando_volta() {
        assert_eq!(quando(dt(10, 23, 30), dt(10, 14, 0)), "às 23:30");
        assert_eq!(quando(dt(11, 7, 0), dt(10, 14, 0)), "amanhã às 07:00");
        assert_eq!(quando(dt(13, 7, 0), dt(10, 14, 0)), "em 13/12 às 07:00");
    }
}
