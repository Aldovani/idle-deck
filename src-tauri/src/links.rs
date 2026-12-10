//! Decide onde abrir as novas janelas pedidas pela página de um jogo
//! (`target="_blank"`, `window.open`, clique do meio).
//!
//! - Mesmo site do jogo                 -> dentro do app (popup com a sessão da conta)
//! - Página de login/autorização        -> dentro do app (senão o login não chega na conta)
//! - Qualquer outro site (wiki, Discord) -> navegador padrão do sistema

use tauri::Url;

/// Domínio registrável (ex.: `play.jogo.com.br` -> `jogo.com.br`), em minúsculas.
fn site(url: &Url) -> Option<String> {
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    Some(psl::domain_str(&host).map(str::to_string).unwrap_or(host))
}

/// Hosts que são só de login: tudo neles fica dentro do app.
const AUTH_HOSTS: &[&str] = &[
    "accounts.google.com",
    "appleid.apple.com",
    "login.microsoftonline.com",
    "login.live.com",
    "id.twitch.tv",
    "api.twitter.com",
];

/// Prefixos de host típicos de serviços de login.
const AUTH_HOST_PREFIXES: &[&str] = &["login.", "auth.", "sso.", "oauth.", "signin.", "accounts.", "account.", "id."];

/// Segmentos de caminho típicos de login/autorização (comparados inteiros,
/// para `/authors` não contar como `/auth`).
const AUTH_PATH_SEGMENTS: &[&str] = &[
    "login", "signin", "sign-in", "sso", "auth", "authorize", "openid", "oauth", "oauth2",
];

fn looks_like_login(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if AUTH_HOSTS.contains(&host.as_str()) || AUTH_HOST_PREFIXES.iter().any(|p| host.starts_with(p)) {
        return true;
    }
    url.path_segments().into_iter().flatten().any(|seg| {
        let seg = seg.to_ascii_lowercase();
        AUTH_PATH_SEGMENTS.contains(&seg.as_str())
    })
}

/// `true` se o link deve abrir no navegador padrão em vez de dentro do app.
pub fn open_externally(game_url: &Url, target: &Url) -> bool {
    // about:blank e afins: popups montados por script (comum em login). Ficam no app.
    if !matches!(target.scheme(), "http" | "https") {
        return false;
    }
    if site(game_url).is_some() && site(game_url) == site(target) {
        return false;
    }
    !looks_like_login(target)
}

#[cfg(test)]
mod tests {
    use super::open_externally;
    use tauri::Url;

    fn ext(game: &str, target: &str) -> bool {
        open_externally(&Url::parse(game).unwrap(), &Url::parse(target).unwrap())
    }

    #[test]
    fn mesmo_site_fica_no_app() {
        assert!(!ext("https://play.jogo.com/", "https://www.jogo.com/loja"));
        assert!(!ext("https://jogo.com.br/", "https://cdn.jogo.com.br/x"));
    }

    #[test]
    fn sites_diferentes_no_mesmo_dominio_publico_sao_externos() {
        // github.io é sufixo público: cada subdomínio é um site diferente.
        assert!(ext("https://meujogo.github.io/", "https://outro.github.io/"));
    }

    #[test]
    fn login_fica_no_app() {
        let g = "https://jogo.com/";
        assert!(!ext(g, "https://accounts.google.com/o/oauth2/v2/auth?client_id=1"));
        assert!(!ext(g, "https://discord.com/oauth2/authorize?client_id=1"));
        assert!(!ext(g, "https://discord.com/api/oauth2/authorize?client_id=1"));
        assert!(!ext(g, "https://www.facebook.com/v18.0/dialog/oauth?client_id=1"));
        assert!(!ext(g, "https://steamcommunity.com/openid/login"));
        assert!(!ext(g, "https://appleid.apple.com/auth/authorize"));
        assert!(!ext(g, "https://id.twitch.tv/oauth2/authorize"));
        assert!(!ext(g, "https://x.com/i/oauth2/authorize"));
    }

    #[test]
    fn links_comuns_vao_para_o_navegador() {
        let g = "https://jogo.com/";
        assert!(ext(g, "https://discord.gg/abc123"));
        assert!(ext(g, "https://discord.com/invite/abc123"));
        assert!(ext(g, "https://jogo.fandom.com/wiki/Guia"));
        assert!(ext(g, "https://www.reddit.com/r/jogo"));
        assert!(ext(g, "https://www.youtube.com/watch?v=x"));
        assert!(ext(g, "https://www.patreon.com/jogo"));
        assert!(ext(g, "https://blog.exemplo.com/authors/fulano"));
    }

    #[test]
    fn popup_em_branco_fica_no_app() {
        assert!(!ext("https://jogo.com/", "about:blank"));
    }
}
