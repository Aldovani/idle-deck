//! Memória e CPU de cada conta (só no Linux).
//!
//! O WebKitGTK não diz qual processo é de qual página, mas cada conta tem a
//! própria pasta em `sessions/<id>`: o processo de rede deixa arquivos dela
//! abertos e o processo da página mapeia o cache HTTP dela na memória. Basta
//! procurar esse caminho em `/proc/<pid>/fd` e `/proc/<pid>/maps`.
//!
//! A memória é a PSS (cada página compartilhada entre processos conta só a
//! fração deste), que é o que de fato dá para liberar fechando a conta. A CPU
//! é a diferença de tempo de processador entre duas leituras; 100% é um núcleo
//! inteiro.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

use crate::memoria::Uso;

const EVERY: Duration = Duration::from_secs(5);

/// Campos de `/proc/<pid>/stat` que interessam.
#[derive(Debug, PartialEq)]
struct Stat {
    ppid: u32,
    /// utime + stime, em ticks do relógio.
    ticks: u64,
    /// Quando o processo começou (distingue um pid reaproveitado).
    start: u64,
}

fn parse_stat(s: &str) -> Option<Stat> {
    // O nome entre parênteses pode ter espaços; o resto vem depois do último ')'.
    let rest = &s[s.rfind(')')? + 2..];
    let f: Vec<&str> = rest.split(' ').collect();
    Some(Stat {
        ppid: f.get(1)?.parse().ok()?,
        ticks: f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?,
        start: f.get(19)?.parse().ok()?,
    })
}

/// Id da conta se `line` contém `<sessions>/<id>/...`.
fn conta_no_caminho<'a>(line: &'a str, sessions: &str) -> Option<&'a str> {
    let rest = &line[line.find(sessions)? + sessions.len()..];
    let id = rest.split('/').next()?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then_some(id)
}

/// Memória do processo em bytes: PSS, ou RSS se o kernel não der a PSS.
fn memoria(pid: u32) -> u64 {
    let campo = |arquivo: &str, nome: &str| -> Option<u64> {
        let s = fs::read_to_string(format!("/proc/{pid}/{arquivo}")).ok()?;
        let linha = s.lines().find(|l| l.starts_with(nome))?;
        let kb: u64 = linha[nome.len()..].trim().trim_end_matches("kB").trim().parse().ok()?;
        Some(kb * 1024)
    };
    campo("smaps_rollup", "Pss:").or_else(|| campo("status", "VmRSS:")).unwrap_or(0)
}

/// Procura `<sessions>/<id>` nos arquivos abertos e nos mapas do processo.
fn conta_do_processo(pid: u32, sessions: &str) -> Option<String> {
    if let Ok(dir) = fs::read_dir(format!("/proc/{pid}/fd")) {
        for e in dir.flatten() {
            if let Ok(alvo) = fs::read_link(e.path()) {
                if let Some(id) = conta_no_caminho(&alvo.to_string_lossy(), sessions) {
                    return Some(id.to_string());
                }
            }
        }
    }
    let maps = fs::read_to_string(format!("/proc/{pid}/maps")).ok()?;
    maps.lines().find_map(|l| conta_no_caminho(l, sessions)).map(str::to_string)
}

fn nome(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default().trim().to_string()
}

#[derive(Clone)]
struct Processo {
    conta: Option<String>,
    pagina: bool,
}

struct Amostrador {
    me: u32,
    /// Com a barra final, para não confundir `sessions/ab` com `sessions/abc`.
    sessions: String,
    tick_hz: f64,
    /// (pid, início) → conta já descoberta. Processo sem conta é procurado de novo.
    conhecidos: HashMap<(u32, u64), Processo>,
    /// (pid, início) → ticks da última leitura.
    antes: HashMap<(u32, u64), u64>,
    quando: Option<Instant>,
}

impl Amostrador {
    fn new(sessions: PathBuf) -> Self {
        // SAFETY: sysconf só consulta uma constante do sistema.
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let mut s = sessions.to_string_lossy().into_owned();
        if !s.ends_with('/') {
            s.push('/');
        }
        Self {
            me: std::process::id(),
            sessions: s,
            tick_hz: if hz > 0 { hz as f64 } else { 100.0 },
            conhecidos: HashMap::new(),
            antes: HashMap::new(),
            quando: None,
        }
    }

    fn amostrar(&mut self) -> Vec<Uso> {
        let agora = Instant::now();
        let dt = self.quando.map(|t| agora.duration_since(t).as_secs_f64());
        self.quando = Some(agora);

        let mut stats: HashMap<u32, Stat> = HashMap::new();
        if let Ok(dir) = fs::read_dir("/proc") {
            for e in dir.flatten() {
                let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
                if let Some(st) = fs::read_to_string(format!("/proc/{pid}/stat")).ok().and_then(|s| parse_stat(&s)) {
                    stats.insert(pid, st);
                }
            }
        }

        // Descendentes deste app (os processos do WebKit podem vir de um sandbox).
        let mut filhos: HashMap<u32, Vec<u32>> = HashMap::new();
        for (&pid, st) in &stats {
            filhos.entry(st.ppid).or_default().push(pid);
        }
        let mut fila = vec![self.me];
        let mut descendentes = Vec::new();
        while let Some(p) = fila.pop() {
            for &c in filhos.get(&p).map(Vec::as_slice).unwrap_or_default() {
                descendentes.push(c);
                fila.push(c);
            }
        }

        let mut vivos = HashMap::new();
        let mut por_conta: HashMap<String, (u64, f64, bool)> = HashMap::new();
        for pid in descendentes {
            let st = &stats[&pid];
            let chave = (pid, st.start);
            let proc = match self.conhecidos.get(&chave) {
                Some(p) if p.conta.is_some() => p.clone(),
                _ => {
                    let n = nome(pid);
                    if !n.starts_with("WebKit") {
                        Processo { conta: None, pagina: false }
                    } else {
                        Processo {
                            conta: conta_do_processo(pid, &self.sessions),
                            // O nome é cortado em 15 letras: "WebKitWebProces".
                            pagina: n.starts_with("WebKitWebProc"),
                        }
                    }
                }
            };
            vivos.insert(chave, proc.clone());
            let Some(conta) = proc.conta else { continue };
            let cpu = match (dt, self.antes.get(&chave)) {
                (Some(dt), Some(&t0)) if dt > 0.0 => st.ticks.saturating_sub(t0) as f64 / self.tick_hz / dt * 100.0,
                _ => f64::NAN,
            };
            let soma = por_conta.entry(conta).or_insert((0, 0.0, false));
            soma.0 += memoria(pid);
            soma.1 += cpu;
            soma.2 |= proc.pagina;
        }
        self.antes = vivos.keys().map(|k| (*k, stats[&k.0].ticks)).collect();
        self.conhecidos = vivos;

        let mut usos: Vec<Uso> = por_conta
            .into_iter()
            // Sem o processo da página o número seria só o da rede, pequeno e enganoso.
            .filter(|(_, (_, _, pagina))| *pagina)
            .map(|(id, (mem, cpu, _))| Uso { id, mem, cpu: cpu.is_finite().then_some(cpu as f32) })
            .collect();
        usos.sort_by(|a, b| a.id.cmp(&b.id));
        usos
    }
}

/// As lives de um site dividem a pasta de sessão (`site-twitch`), então o uso
/// vem pela sessão. Se só uma conta aberta usa essa sessão, o uso é dela.
fn atribuir_sessoes(app: &AppHandle, usos: &mut [Uso]) {
    use tauri::Manager;
    let state = app.state::<crate::AppState>();
    let accounts = state.accounts.lock().unwrap();
    for u in usos.iter_mut() {
        if accounts.iter().any(|a| a.id == u.id) {
            continue;
        }
        let mut donas = accounts.iter().filter(|a| !a.paused && crate::lives::sessao(a) == u.id);
        if let (Some(dona), None) = (donas.next(), donas.next()) {
            u.id = dona.id.clone();
        }
    }
}

pub fn start(app: AppHandle, sessions: PathBuf) {
    thread::spawn(move || {
        let mut a = Amostrador::new(sessions);
        loop {
            let mut usos = a.amostrar();
            atribuir_sessoes(&app, &mut usos);
            crate::memoria::verificar(&app, &usos);
            let _ = app.emit("account-usage", usos);
            thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_stat_mesmo_com_espacos_no_nome() {
        let s = "641923 (WebKit Web) S 641696 641696 641696 0 -1 4194560 1 0 0 0 1500 250 0 0 20 0 30 0 123456 0 0";
        assert_eq!(parse_stat(s), Some(Stat { ppid: 641696, ticks: 1750, start: 123456 }));
        assert_eq!(parse_stat("lixo"), None);
    }

    #[test]
    fn acha_a_conta_no_caminho() {
        let s = "/home/u/.local/share/app/sessions/";
        let l = "7f00-7f10 r--s 00000000 103:02 1 /home/u/.local/share/app/sessions/18efe707/WebKitCache/Version 16/x";
        assert_eq!(conta_no_caminho(l, s), Some("18efe707"));
        assert_eq!(conta_no_caminho("/home/u/.local/share/app/sessions/abc", s), Some("abc"));
        assert_eq!(conta_no_caminho("/home/u/.local/share/app/sessions/", s), None);
        assert_eq!(conta_no_caminho("/outra/sessions/abc/x", s), None);
        assert_eq!(conta_no_caminho("/home/u/.local/share/app/sessions/a b/x", s), None);
    }

    #[test]
    fn mede_os_processos_deste_app() {
        // Sem WebKit nos testes: só confere que a leitura do /proc roda sem conta.
        let mut a = Amostrador::new(PathBuf::from("/nao/existe/sessions"));
        assert!(a.amostrar().is_empty());
        assert!(a.amostrar().is_empty());
        assert!(memoria(std::process::id()) > 0);
    }
}
