/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Installation des applications web (PWA).
//!
//! 1. Quand une page est chargée, on cherche `<link rel="manifest">` (SCRIPT_MANIFESTE).
//! 2. « Installer » télécharge le manifeste et l'icône, puis crée un raccourci
//!    `~/.local/share/applications/osmium-pwa-<id>.desktop`.
//! 3. Le raccourci lance `osmium-browser --app <adresse> --app-id <id>` : une fenêtre
//!    sans onglets ni barre d'adresse, avec son propre profil.

use crate::langue::{tr, trf};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::Value;
use url::Url;

/// Script exécuté dans la page : renvoie l'adresse du manifeste, ou `null`.
pub const SCRIPT_MANIFESTE: &str = r#"(() => {
    const lien = document.querySelector('link[rel~="manifest"]');
    return lien ? lien.href : null;
})()"#;

/// Taille maximale téléchargée (manifeste ou icône).
const TAILLE_MAX: u64 = 5 * 1024 * 1024;

/// Dossier des données d'Osmium Browser.
pub fn dossier_donnees() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("osmium-browser"))
}

/// Dossier d'une application installée (icône + profil).
pub fn dossier_app(id: &str) -> Option<PathBuf> {
    Some(dossier_donnees()?.join("pwa").join(id))
}

fn telecharger(url: &Url) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .build();
    let reponse = agent
        .get(url.as_str())
        .set("User-Agent", "OsmiumBrowser")
        .call()
        .map_err(|e| trf("téléchargement de {url} impossible : {erreur}", &[("url", url.as_str()), ("erreur", &e.to_string())]))?;
    let mut octets = Vec::new();
    reponse
        .into_reader()
        .take(TAILLE_MAX)
        .read_to_end(&mut octets)
        .map_err(|e| trf("lecture de {url} impossible : {erreur}", &[("url", url.as_str()), ("erreur", &e.to_string())]))?;
    Ok(octets)
}

/// Transforme un nom en identifiant de fichier : « Mon Appli ! » → « mon-appli ».
fn identifiant(nom: &str) -> String {
    let mut id = String::new();
    for c in nom.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_matches('-');
    let id: String = id.chars().take(30).collect();
    if id.is_empty() { "app".to_string() } else { id }
}

/// Choisit la meilleure icône du manifeste : la plus grande, en PNG de préférence.
fn choisir_icone(manifeste: &Value, base: &Url) -> Option<Url> {
    let icones = manifeste.get("icons")?.as_array()?;
    let mut meilleure: Option<(u32, Url)> = None;
    for icone in icones {
        let Some(src) = icone.get("src").and_then(Value::as_str) else {
            continue;
        };
        let Ok(url) = base.join(src) else {
            continue;
        };
        // Les icônes « monochrome » ne sont pas faites pour un menu d'applications.
        let usage = icone
            .get("purpose")
            .and_then(Value::as_str)
            .unwrap_or("any");
        if !usage
            .split_whitespace()
            .any(|p| p == "any" || p == "maskable")
        {
            continue;
        }
        let taille = icone
            .get("sizes")
            .and_then(Value::as_str)
            .unwrap_or("")
            .split_whitespace()
            .filter_map(|s| {
                if s == "any" {
                    return Some(1024);
                }
                s.split(['x', 'X']).next()?.parse::<u32>().ok()
            })
            .max()
            .unwrap_or(0);
        let est_png = url.path().to_lowercase().ends_with(".png")
            || icone.get("type").and_then(Value::as_str) == Some("image/png");
        // Petit bonus pour le PNG : tous les menus d'applications l'affichent.
        let score = taille + if est_png { 1 } else { 0 };
        if meilleure.as_ref().is_none_or(|(s, _)| score > *s) {
            meilleure = Some((score, url));
        }
    }
    meilleure.map(|(_, url)| url)
}

/// Échappe un argument pour la ligne `Exec=` d'un fichier .desktop.
fn argument_desktop(texte: &str) -> String {
    let echappe = texte
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
        .replace('%', "%%");
    format!("\"{echappe}\"")
}

/// Installe l'application web décrite par `manifeste` (trouvé sur la page `page`).
/// Renvoie le nom de l'application. Fonction bloquante : à lancer dans un thread.
pub fn installer(manifeste_url: &Url, page: &Url) -> Result<String, String> {
    let texte = telecharger(manifeste_url)?;
    let manifeste: Value = serde_json::from_slice(&texte)
        .map_err(|e| trf("le manifeste de l'application est invalide : {erreur}", &[("erreur", &e.to_string())]))?;

    let nom = ["name", "short_name"]
        .iter()
        .find_map(|cle| manifeste.get(*cle).and_then(Value::as_str))
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .or_else(|| page.host_str().map(str::to_string))
        .unwrap_or_else(|| tr("Application web"));

    let adresse = manifeste
        .get("start_url")
        .and_then(Value::as_str)
        .and_then(|s| manifeste_url.join(s).ok())
        .unwrap_or_else(|| page.clone());

    let mut empreinte = DefaultHasher::new();
    adresse.as_str().hash(&mut empreinte);
    let id = format!(
        "{}-{:06x}",
        identifiant(&nom),
        empreinte.finish() & 0xff_ffff
    );

    let dossier = dossier_app(&id).ok_or_else(|| tr("dossier personnel introuvable"))?;
    fs::create_dir_all(&dossier).map_err(|e| e.to_string())?;

    // Icône (si elle échoue, on garde l'icône générique du navigateur).
    let mut icone = "osmium-browser".to_string();
    if let Some(url_icone) = choisir_icone(&manifeste, manifeste_url) {
        if let Ok(octets) = telecharger(&url_icone) {
            let extension = if url_icone.path().to_lowercase().ends_with(".svg") {
                "svg"
            } else {
                "png"
            };
            let chemin = dossier.join(format!("icone.{extension}"));
            if fs::write(&chemin, octets).is_ok() {
                icone = chemin.to_string_lossy().into_owned();
            }
        }
    }

    // Copie du manifeste, utile pour plus tard (désinstallation, mise à jour).
    let _ = fs::write(dossier.join("manifest.json"), &texte);

    let executable = crate::hote::executable_pour_le_menu()
        .ok_or_else(|| tr("dossier personnel introuvable"))?;
    let applications = dossier_applications().ok_or_else(|| tr("dossier personnel introuvable"))?;
    fs::create_dir_all(&applications).map_err(|e| e.to_string())?;

    let raccourci = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={nom}\n\
         Comment=Application web ({hote}) — Osmium Browser\n\
         Exec={exe} --app {adresse} --app-id {id}\n\
         Icon={icone}\n\
         Terminal=false\n\
         Categories=Network;\n\
         StartupWMClass=osmium-pwa-{id}\n\
         X-Osmium-PWA={id}\n\
         X-Osmium-URL={url}\n",
        nom = nom.replace('\n', " "),
        hote = adresse.host_str().unwrap_or(""),
        // Flatpak : « flatpak run --command=… id » est déjà une ligne de commande
        exe = if crate::hote::flatpak().is_some() {
            executable.clone()
        } else {
            argument_desktop(&executable)
        },
        adresse = argument_desktop(adresse.as_str()),
        url = adresse.as_str(),
    );
    let fichier = applications.join(format!("osmium-pwa-{id}.desktop"));
    fs::write(&fichier, raccourci).map_err(|e| e.to_string())?;

    let _ = crate::hote::commande("update-desktop-database")
        .arg(&applications)
        .status();

    Ok(nom)
}

/// Une application web installée.
#[derive(Clone)]
pub struct AppInstallee {
    pub id: String,
    pub nom: String,
    pub url: Url,
    /// Chemin de l'icône (PNG ou SVG), s'il y en a une.
    pub icone: Option<PathBuf>,
}

fn dossier_applications() -> Option<PathBuf> {
    Some(crate::hote::donnees_du_systeme()?.join("applications"))
}

/// Liste les applications web installées par Osmium Browser.
pub fn lister() -> Vec<AppInstallee> {
    let Some(dossier) = dossier_applications() else {
        return Vec::new();
    };
    let Ok(entrees) = fs::read_dir(&dossier) else {
        return Vec::new();
    };
    let mut apps: Vec<AppInstallee> = entrees
        .flatten()
        .filter(|e| {
            let nom = e.file_name().to_string_lossy().into_owned();
            nom.starts_with("osmium-pwa-") && nom.ends_with(".desktop")
        })
        .filter_map(|e| lire_raccourci(&fs::read_to_string(e.path()).ok()?))
        .collect();
    apps.sort_by_key(|a| a.nom.to_lowercase());
    apps
}

fn lire_raccourci(texte: &str) -> Option<AppInstallee> {
    let valeur = |cle: &str| {
        texte
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{cle}=")))
            .map(str::to_string)
    };
    let id = valeur("X-Osmium-PWA")?;
    let nom = valeur("Name").unwrap_or_else(|| id.clone());
    // Les anciennes installations n'ont pas X-Osmium-URL : on lit l'adresse dans Exec.
    let url = valeur("X-Osmium-URL")
        .or_else(|| {
            let exec = valeur("Exec")?;
            let apres = exec.split("--app ").nth(1)?;
            let adresse = apres.trim_start_matches('"');
            let fin = adresse.find('"').unwrap_or(adresse.len());
            Some(adresse[..fin].replace("%%", "%"))
        })
        .and_then(|u| Url::parse(&u).ok())?;
    let icone = valeur("Icon")
        .map(PathBuf::from)
        .filter(|chemin| chemin.is_absolute() && chemin.exists());
    Some(AppInstallee {
        id,
        nom,
        url,
        icone,
    })
}

/// Lance une application installée dans sa propre fenêtre.
pub fn ouvrir(app: &AppInstallee) {
    if let Ok(executable) = std::env::current_exe() {
        let _ = std::process::Command::new(executable)
            .arg("--app")
            .arg(app.url.as_str())
            .arg("--app-id")
            .arg(&app.id)
            .spawn();
    }
}

/// Désinstalle une application : raccourci, icône et profil (cookies, données).
pub fn desinstaller(id: &str) -> Result<(), String> {
    // Sécurité : l'identifiant ne doit pas pouvoir sortir du dossier des applications.
    if id.is_empty() || id.contains('/') || id.contains("..") {
        return Err(tr("identifiant d'application invalide"));
    }
    let applications = dossier_applications().ok_or_else(|| tr("dossier personnel introuvable"))?;
    let raccourci = applications.join(format!("osmium-pwa-{id}.desktop"));
    fs::remove_file(&raccourci)
        .map_err(|e| trf("suppression du raccourci impossible : {erreur}", &[("erreur", &e.to_string())]))?;
    if let Some(dossier) = dossier_app(id) {
        let _ = fs::remove_dir_all(dossier);
    }
    let _ = crate::hote::commande("update-desktop-database")
        .arg(&applications)
        .status();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lire_ancien_raccourci() {
        let texte = "[Desktop Entry]\nName=Excalidraw\nExec=\"/usr/bin/x\" --app \"https://excalidraw.com/\" --app-id excalidraw-1\nX-Osmium-PWA=excalidraw-1\n";
        let app = lire_raccourci(texte).unwrap();
        assert_eq!(app.url.as_str(), "https://excalidraw.com/");
        assert_eq!(app.nom, "Excalidraw");
    }

    #[test]
    fn identifiant_propre() {
        assert_eq!(identifiant("Mon Appli !"), "mon-appli");
        assert_eq!(identifiant("??"), "app");
    }

    #[test]
    fn exec_echappe_les_pourcents() {
        assert_eq!(
            argument_desktop("https://a.fr/?q=%20"),
            "\"https://a.fr/?q=%%20\""
        );
    }

    #[test]
    fn icone_la_plus_grande() {
        let m: Value = serde_json::from_str(
            r#"{"icons":[{"src":"a.png","sizes":"192x192"},{"src":"b.png","sizes":"512x512"}]}"#,
        )
        .unwrap();
        let base = Url::parse("https://ex.fr/manifest.json").unwrap();
        assert_eq!(
            choisir_icone(&m, &base).unwrap().as_str(),
            "https://ex.fr/b.png"
        );
    }
}
