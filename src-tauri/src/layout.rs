//! Posição de cada conta na área abaixo da barra, conforme o layout escolhido.

/// Layouts disponíveis (salvos em `settings.json` pelo nome).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Layout {
    /// Grade quase quadrada (colunas = ⌈√n⌉).
    Auto,
    /// Todas lado a lado, numa linha.
    Linha,
    /// Número fixo de colunas (1 a 4).
    Colunas(usize),
    /// A primeira conta grande à esquerda; as outras empilhadas à direita.
    Destaque,
    /// A primeira conta grande em cima; as outras lado a lado embaixo (até 4 por linha).
    Dashboard,
}

/// Nomes aceitos (os mesmos do seletor em `index.html`).
#[cfg(test)]
pub const NAMES: &[&str] = &["auto", "linha", "colunas-1", "colunas-2", "colunas-3", "colunas-4", "destaque", "dashboard"];

impl Layout {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "auto" => Self::Auto,
            "linha" => Self::Linha,
            "destaque" => Self::Destaque,
            "dashboard" => Self::Dashboard,
            _ => {
                let n: usize = name.strip_prefix("colunas-")?.parse().ok()?;
                if !(1..=4).contains(&n) {
                    return None;
                }
                Self::Colunas(n)
            }
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Grade com `cols` colunas, preenchida linha por linha.
fn grid(n: usize, cols: usize, w: f64, h: f64, gap: f64) -> Vec<Rect> {
    let cols = cols.clamp(1, n.max(1));
    let rows = n.div_ceil(cols);
    let cell_w = (w - gap * (cols as f64 - 1.0)) / cols as f64;
    let cell_h = (h - gap * (rows as f64 - 1.0)) / rows as f64;
    (0..n)
        .map(|i| {
            let (c, r) = (i % cols, i / cols);
            Rect {
                x: c as f64 * (cell_w + gap),
                y: r as f64 * (cell_h + gap),
                w: cell_w.max(1.0),
                h: cell_h.max(1.0),
            }
        })
        .collect()
}

/// Retângulos (relativos ao canto da área das contas) para `n` contas.
pub fn cells(layout: Layout, n: usize, w: f64, h: f64, gap: f64) -> Vec<Rect> {
    if n == 0 {
        return Vec::new();
    }
    match layout {
        Layout::Auto => grid(n, (n as f64).sqrt().ceil() as usize, w, h, gap),
        Layout::Linha => grid(n, n, w, h, gap),
        Layout::Colunas(k) => grid(n, k, w, h, gap),
        Layout::Destaque if n == 1 => grid(1, 1, w, h, gap),
        Layout::Destaque => {
            let main_w = ((w - gap) * 2.0 / 3.0).round();
            let side_x = main_w + gap;
            let mut cells = vec![Rect { x: 0.0, y: 0.0, w: main_w.max(1.0), h: h.max(1.0) }];
            cells.extend(grid(n - 1, 1, w - side_x, h, gap).into_iter().map(|r| Rect { x: r.x + side_x, ..r }));
            cells
        }
        Layout::Dashboard if n == 1 => grid(1, 1, w, h, gap),
        Layout::Dashboard => {
            let main_h = ((h - gap) * 2.0 / 3.0).round();
            let baixo_y = main_h + gap;
            let mut cells = vec![Rect { x: 0.0, y: 0.0, w: w.max(1.0), h: main_h.max(1.0) }];
            cells.extend(grid(n - 1, (n - 1).min(4), w, h - baixo_y, gap).into_iter().map(|r| Rect { y: r.y + baixo_y, ..r }));
            cells
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f64 = 1200.0;
    const H: f64 = 800.0;

    #[test]
    fn le_os_nomes() {
        for name in NAMES {
            assert!(Layout::parse(name).is_some(), "{name}");
        }
        assert_eq!(Layout::parse("colunas-0"), None);
        assert_eq!(Layout::parse("colunas-5"), None);
        assert_eq!(Layout::parse("qualquer"), None);
    }

    #[test]
    fn automatico_e_o_de_sempre() {
        // 3 contas: 2 colunas, 2 linhas (a última linha com uma só).
        let c = cells(Layout::Auto, 3, W, H, 0.0);
        assert_eq!(c[0], Rect { x: 0.0, y: 0.0, w: 600.0, h: 400.0 });
        assert_eq!(c[1], Rect { x: 600.0, y: 0.0, w: 600.0, h: 400.0 });
        assert_eq!(c[2], Rect { x: 0.0, y: 400.0, w: 600.0, h: 400.0 });
    }

    #[test]
    fn linha_e_colunas() {
        let c = cells(Layout::Linha, 4, W, H, 0.0);
        assert!(c.iter().all(|r| r.y == 0.0 && r.w == 300.0 && r.h == H));
        let c = cells(Layout::Colunas(1), 3, W, H, 0.0);
        assert!(c.iter().all(|r| r.x == 0.0 && r.w == W));
        assert_eq!(c[2].y, 2.0 * H / 3.0);
        // Mais colunas que contas: usa só as necessárias.
        let c = cells(Layout::Colunas(4), 2, W, H, 0.0);
        assert_eq!(c[1], Rect { x: 600.0, y: 0.0, w: 600.0, h: H });
    }

    #[test]
    fn destaque_principal_grande_e_resto_empilhado() {
        let c = cells(Layout::Destaque, 3, W, H, 0.0);
        assert_eq!(c[0], Rect { x: 0.0, y: 0.0, w: 800.0, h: H });
        assert_eq!(c[1], Rect { x: 800.0, y: 0.0, w: 400.0, h: 400.0 });
        assert_eq!(c[2], Rect { x: 800.0, y: 400.0, w: 400.0, h: 400.0 });
        // Uma conta só ocupa tudo.
        assert_eq!(cells(Layout::Destaque, 1, W, H, 0.0)[0], Rect { x: 0.0, y: 0.0, w: W, h: H });
    }

    #[test]
    fn dashboard_principal_em_cima_e_resto_embaixo() {
        let c = cells(Layout::Dashboard, 3, W, 900.0, 0.0);
        assert_eq!(c[0], Rect { x: 0.0, y: 0.0, w: W, h: 600.0 });
        assert_eq!(c[1], Rect { x: 0.0, y: 600.0, w: 600.0, h: 300.0 });
        assert_eq!(c[2], Rect { x: 600.0, y: 600.0, w: 600.0, h: 300.0 });
        assert_eq!(cells(Layout::Dashboard, 1, W, H, 0.0)[0], Rect { x: 0.0, y: 0.0, w: W, h: H });
    }

    #[test]
    fn com_espaco_entre_as_contas_nada_se_sobrepoe() {
        for name in NAMES {
            let layout = Layout::parse(name).unwrap();
            for n in 1..=9 {
                let c = cells(layout, n, W, H, 2.0);
                assert_eq!(c.len(), n);
                for (i, a) in c.iter().enumerate() {
                    assert!(a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= W + 0.01 && a.y + a.h <= H + 0.01, "{name} {n}");
                    for b in &c[i + 1..] {
                        let overlap = a.x < b.x + b.w - 0.01 && b.x < a.x + a.w - 0.01
                            && a.y < b.y + b.h - 0.01 && b.y < a.y + a.h - 0.01;
                        assert!(!overlap, "{name} com {n} contas: {a:?} e {b:?}");
                    }
                }
            }
        }
    }
}
