//! Téléchargements.
//!
//! Servo ne sait pas encore télécharger de fichiers : un lien vers un .zip ou un .pdf
//! ne donne rien. Osmium Browser repère ces liens et télécharge lui-même le fichier
//! dans le dossier « Téléchargements ».
//!
//! Limite : le téléchargement se fait sans les cookies du site. Les fichiers publics
//! marchent ; ceux qui demandent d'être connecté au site peuvent échouer.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use url::Url;

/// Ajouté à l'adresse d'un lien `<a download>` cliqué, pour le reconnaître.
pub const MARQUEUR: &str = "osmium-telecharger";

/// Script installé dans chaque page : un clic sur un lien `<a download>` devient un téléchargement.
pub const SCRIPT_LIENS: &str = r#"
(function () {
    if (window.__osmiumTelechargement) return;
    window.__osmiumTelechargement = true;
    document.addEventListener('click', function (e) {
        var lien = e.target && e.target.closest ? e.target.closest('a[download]') : null;
        if (!lien || !/^https?:/.test(lien.href)) return;
        e.preventDefault();
        location.href = lien.href.split('#')[0] + '#osmium-telecharger';
    }, true);
})();
"#;

/// Vrai si la page est celle que Servo affiche pour un fichier qu'il ne sait pas montrer.
pub const SCRIPT_TYPE_INCONNU: &str = "!!(document.body && document.body.children.length === 1 \
    && /^Unknown content type \\(/.test(document.body.textContent.trim()))";

/// Extensions de fichiers que Servo ne peut pas afficher : on les télécharge.
const EXTENSIONS: &[&str] = &[
    "zip", "7z", "rar", "gz", "tgz", "bz2", "xz", "zst", "tar", "iso", "img", "exe", "msi",
    "deb", "rpm", "appimage", "apk", "dmg", "pkg", "jar", "pdf", "doc", "docx", "odt", "xls",
    "xlsx", "ods", "ppt", "pptx", "odp", "epub", "csv", "torrent", "bin", "flatpakref",
];

/// Ce lien mène-t-il à un fichier à télécharger ?
pub fn est_un_fichier(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if url.fragment() == Some(MARQUEUR) {
        return true;
    }
    let chemin = url.path().to_lowercase();
    let nom = chemin.rsplit('/').next().unwrap_or("");
    nom.rsplit_once('.')
        .is_some_and(|(_, extension)| EXTENSIONS.contains(&extension))
}

/// Le dossier « Téléchargements » de l'utilisateur.
pub fn dossier() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|maison| maison.join("Téléchargements")))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Nom de fichier propre (sans dossier ni caractère gênant).
fn nettoyer(nom: &str) -> String {
    let nom: String = nom
        .chars()
        .map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c })
        .collect();
    let nom = nom.trim().trim_start_matches('.').to_string();
    if nom.is_empty() { "telechargement".to_string() } else { nom }
}

/// Nom donné par le serveur (`Content-Disposition: attachment; filename="x.zip"`).
fn nom_du_serveur(entete: &str) -> Option<String> {
    for partie in entete.split(';') {
        let partie = partie.trim();
        if let Some(valeur) = partie.strip_prefix("filename*=") {
            // filename*=UTF-8''nom%20encodé.zip
            let encode = valeur.rsplit("''").next().unwrap_or(valeur);
            return percent_encoding::percent_decode_str(encode.trim_matches('"'))
                .decode_utf8()
                .ok()
                .map(|n| n.into_owned());
        }
    }
    entete.split(';').find_map(|partie| {
        partie
            .trim()
            .strip_prefix("filename=")
            .map(|v| v.trim_matches('"').to_string())
    })
}

/// Nom depuis l'adresse : https://site/dossier/fichier%20v2.zip → « fichier v2.zip ».
fn nom_de_l_adresse(url: &Url) -> String {
    let dernier = url.path_segments().and_then(|mut s| s.next_back()).unwrap_or("");
    percent_encoding::percent_decode_str(dernier)
        .decode_utf8_lossy()
        .into_owned()
}

/// Chemin libre : « x.zip », sinon « x (1).zip », « x (2).zip »…
fn chemin_libre(dossier: &Path, nom: &str) -> PathBuf {
    let premier = dossier.join(nom);
    if !premier.exists() {
        return premier;
    }
    let (base, extension) = match nom.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b.to_string(), format!(".{e}")),
        _ => (nom.to_string(), String::new()),
    };
    (1..)
        .map(|n| dossier.join(format!("{base} ({n}){extension}")))
        .find(|c| !c.exists())
        .unwrap()
}

/// Télécharge le fichier (à appeler dans un thread) et renvoie son chemin.
pub fn telecharger(url: &Url, page: Option<&Url>) -> Result<PathBuf, String> {
    let mut url = url.clone();
    if url.fragment() == Some(MARQUEUR) {
        url.set_fragment(None);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(20))
        .timeout_read(Duration::from_secs(60))
        .build();
    let mut requete = agent.get(url.as_str()).set(
        "User-Agent",
        "Mozilla/5.0 (X11; Linux x86_64) OsmiumBrowser",
    );
    if let Some(page) = page {
        requete = requete.set("Referer", page.as_str());
    }
    let reponse = requete.call().map_err(|e| e.to_string())?;

    let nom = reponse
        .header("Content-Disposition")
        .and_then(nom_du_serveur)
        .unwrap_or_else(|| nom_de_l_adresse(&url));
    let dossier = dossier();
    fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;
    let destination = chemin_libre(&dossier, &nettoyer(&nom));

    // Écrit d'abord dans « fichier.part », renommé une fois terminé.
    let partiel = destination.with_file_name(format!(
        "{}.part",
        destination.file_name().unwrap_or_default().to_string_lossy()
    ));
    let resultat = (|| -> io::Result<()> {
        let mut fichier = File::create(&partiel)?;
        io::copy(&mut reponse.into_reader(), &mut fichier)?;
        fichier.flush()?;
        fs::rename(&partiel, &destination)
    })();
    if let Err(erreur) = resultat {
        let _ = fs::remove_file(&partiel);
        return Err(erreur.to_string());
    }
    Ok(destination)
}

/// Ouvre le dossier des téléchargements (Osmium Fichiers ou le gestionnaire par défaut).
pub fn ouvrir_dossier() {
    let _ = std::process::Command::new("xdg-open").arg(dossier()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconnait_les_fichiers() {
        assert!(est_un_fichier(&Url::parse("https://a.fr/x/setup.EXE").unwrap()));
        assert!(est_un_fichier(&Url::parse("https://a.fr/doc.pdf?v=2").unwrap()));
        assert!(est_un_fichier(&Url::parse("https://a.fr/page#osmium-telecharger").unwrap()));
        assert!(!est_un_fichier(&Url::parse("https://a.fr/page.html").unwrap()));
        assert!(!est_un_fichier(&Url::parse("https://a.fr/").unwrap()));
        assert!(!est_un_fichier(&Url::parse("file:///tmp/a.zip").unwrap()));
    }

    #[test]
    fn nom_donne_par_le_serveur() {
        assert_eq!(nom_du_serveur("attachment; filename=\"a b.zip\"").as_deref(), Some("a b.zip"));
        assert_eq!(
            nom_du_serveur("attachment; filename=\"x\"; filename*=UTF-8''%C3%A9t%C3%A9.pdf").as_deref(),
            Some("été.pdf")
        );
        assert_eq!(nettoyer("../../etc/passwd"), "_.._etc_passwd");
    }
}
