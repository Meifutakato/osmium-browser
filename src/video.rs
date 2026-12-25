//! Lecteur Osmium : les vidéos YouTube sont lues par mpv (avec yt-dlp).
//!
//! Servo ne sait pas encore lire les vidéos YouTube (il lui manque les « Media Source
//! Extensions »). En attendant, un clic sur une vidéo l'ouvre dans mpv, le lecteur
//! d'OsmiumOS : HD, fluide, léger en mémoire.

use crate::langue::{tr, trf};
use std::process::Command;

use url::Url;

/// Ajouté à l'adresse d'une vidéo cliquée dans YouTube, pour la reconnaître.
pub const MARQUEUR: &str = "osmium-video";

/// Script pour les pages YouTube : YouTube change de page sans vraie navigation
/// (il réécrit la page lui-même), donc on attrape le clic avant lui.
pub const SCRIPT_YOUTUBE: &str = r#"
(function () {
    if (window.__osmiumVideo) return;
    window.__osmiumVideo = true;
    window.addEventListener('click', function (e) {
        if (e.button !== 0 || e.ctrlKey || e.shiftKey || e.metaKey) return;
        var lien = e.target && e.target.closest ? e.target.closest('a[href]') : null;
        if (!lien) return;
        var h = lien.href || '';
        if (!/\/watch\?|\/shorts\/|youtu\.be\//.test(h)) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        location.href = h.split('#')[0] + '#osmium-video';
    }, true);
})();
"#;

/// Est-ce une page YouTube (où installer le script) ?
pub fn est_youtube(url: &Url) -> bool {
    url.host_str().is_some_and(|h| {
        h == "youtube.com" || h.ends_with(".youtube.com") || h == "youtu.be"
    })
}

/// Est-ce l'adresse d'une vidéo YouTube précise ?
pub fn est_une_video(url: &Url) -> bool {
    if !est_youtube(url) {
        return false;
    }
    if url.host_str() == Some("youtu.be") {
        return url.path().len() > 1;
    }
    (url.path() == "/watch" && url.query_pairs().any(|(cle, _)| cle == "v"))
        || url.path().starts_with("/shorts/")
        || url.path().starts_with("/live/")
}

/// Adresse propre à donner à mpv (sans le marqueur).
fn adresse_propre(url: &Url) -> Url {
    let mut url = url.clone();
    if url.fragment() == Some(MARQUEUR) {
        url.set_fragment(None);
    }
    url
}

fn present(programme: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|chemins| {
        std::env::split_paths(&chemins).any(|dossier| dossier.join(programme).is_file())
    })
}

/// Lance la vidéo dans mpv. Renvoie le message à afficher.
pub fn lire(url: &Url) -> String {
    let manquants: Vec<&str> = ["mpv", "yt-dlp"]
        .into_iter()
        .filter(|p| !present(p))
        .collect();
    if !manquants.is_empty() {
        return trf(
            "Lecteur Osmium : il manque {programmes}. Installe-les avec : sudo pacman -S mpv yt-dlp",
            &[("programmes", &manquants.join(" + "))],
        );
    }
    let url = adresse_propre(url);
    let lancement = Command::new("mpv")
        .args([
            "--force-window=immediate",
            "--keep-open=yes",
            // 1080p maximum : évite de saturer la mémoire et le réseau sur un portable
            "--ytdl-format=bestvideo[height<=?1080]+bestaudio/best",
            "--title=${media-title} — Lecteur Osmium",
        ])
        .arg(url.as_str())
        .spawn();
    match lancement {
        Ok(_) => tr("Vidéo ouverte dans le lecteur Osmium (mpv)…"),
        Err(erreur) => trf("Lecteur Osmium : impossible de lancer mpv ({erreur})", &[("erreur", &erreur.to_string())]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn reconnait_les_videos() {
        assert!(est_une_video(&u("https://www.youtube.com/watch?v=abc")));
        assert!(est_une_video(&u("https://m.youtube.com/watch?v=abc&t=3#osmium-video")));
        assert!(est_une_video(&u("https://youtu.be/abc")));
        assert!(est_une_video(&u("https://www.youtube.com/shorts/abc")));
        assert!(!est_une_video(&u("https://www.youtube.com/results?search_query=x")));
        assert!(!est_une_video(&u("https://www.youtube.com/")));
        assert!(!est_une_video(&u("https://example.com/watch?v=abc")));
        assert_eq!(
            adresse_propre(&u("https://www.youtube.com/watch?v=a#osmium-video")).as_str(),
            "https://www.youtube.com/watch?v=a"
        );
    }
}
