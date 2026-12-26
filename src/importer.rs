/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Import des favoris des autres navigateurs installés (premier lancement).
//!
//! - Chromium, Chrome, Brave, Vivaldi, Edge, Opera : fichier `Bookmarks` (JSON).
//! - Firefox (et LibreWolf, Floorp…) : `places.sqlite` copié puis lu par l'outil `sqlite3`
//!   (la copie évite le verrou de Firefox ouvert) ; à défaut, la sauvegarde automatique
//!   `bookmarkbackups/*.jsonlz4` que Firefox refait chaque jour.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Un navigateur dont on a trouvé les favoris.
#[derive(Clone)]
pub struct Source {
    /// « Firefox », « Chromium (Profil 1) »…
    pub nom: String,
    /// Fichier `Bookmarks` (Chromium) ou dossier du profil (Firefox).
    chemin: PathBuf,
    firefox: bool,
}

/// Navigateurs de la famille Chromium : (nom, dossier sous ~/.config ou ~/.var/app/…/config).
const CHROMIUM: &[(&str, &str)] = &[
    ("Chromium", "chromium"),
    ("Google Chrome", "google-chrome"),
    ("Brave", "BraveSoftware/Brave-Browser"),
    ("Vivaldi", "vivaldi"),
    ("Microsoft Edge", "microsoft-edge"),
    ("Opera", "opera"),
];

/// Applications Flatpak de la famille Chromium : (nom, identifiant, dossier).
const CHROMIUM_FLATPAK: &[(&str, &str, &str)] = &[
    ("Chromium", "org.chromium.Chromium", "chromium"),
    ("Google Chrome", "com.google.Chrome", "google-chrome"),
    ("Brave", "com.brave.Browser", "BraveSoftware/Brave-Browser"),
    ("Vivaldi", "com.vivaldi.Vivaldi", "vivaldi"),
    ("Microsoft Edge", "com.microsoft.Edge", "microsoft-edge"),
];

/// Famille Firefox : (nom, dossier des profils relatif au dossier personnel).
const FIREFOX: &[(&str, &str)] = &[
    ("Firefox", ".mozilla/firefox"),
    // Firefox 147 et plus : dossiers XDG
    ("Firefox", ".config/mozilla/firefox"),
    ("Firefox", ".var/app/org.mozilla.firefox/config/mozilla/firefox"),
    ("Firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"),
    ("Firefox", "snap/firefox/common/.mozilla/firefox"),
    ("LibreWolf", ".librewolf"),
    ("LibreWolf", ".var/app/io.gitlab.librewolf-community/.librewolf"),
    ("Floorp", ".floorp"),
    ("Zen", ".zen"),
];

/// Navigateurs installés dont on peut importer les favoris.
pub fn sources() -> Vec<Source> {
    let Some(maison) = dirs::home_dir() else {
        return Vec::new();
    };
    let config = dirs::config_dir().unwrap_or_else(|| maison.join(".config"));
    let mut trouvees = Vec::new();

    let mut chromium = |nom: &str, dossier: PathBuf| {
        for profil in profils_chromium(&dossier) {
            let fichier = dossier.join(&profil).join("Bookmarks");
            if fichier.is_file() {
                let nom = if profil == "Default" { nom.to_string() } else { format!("{nom} ({profil})") };
                trouvees.push(Source { nom, chemin: fichier, firefox: false });
            }
        }
    };
    for (nom, dossier) in CHROMIUM {
        chromium(nom, config.join(dossier));
    }
    for (nom, id, dossier) in CHROMIUM_FLATPAK {
        chromium(nom, maison.join(".var/app").join(id).join("config").join(dossier));
    }

    for (nom, dossier) in FIREFOX {
        let Ok(profils) = std::fs::read_dir(maison.join(dossier)) else {
            continue;
        };
        let mut profils: Vec<PathBuf> = profils.flatten().map(|e| e.path()).collect();
        profils.sort();
        let profils: Vec<PathBuf> = profils
            .into_iter()
            .filter(|p| p.join("places.sqlite").is_file() || derniere_sauvegarde(p).is_some())
            .collect();
        let plusieurs = profils.len() > 1;
        for profil in profils {
            let nom = if plusieurs {
                let court = profil.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                // « abcd1234.default-release » → « default-release »
                let court = court.split_once('.').map_or(court.clone(), |(_, s)| s.to_string());
                format!("{nom} ({court})")
            } else {
                nom.to_string()
            };
            if trouvees.iter().any(|s: &Source| s.chemin == profil) {
                continue;
            }
            trouvees.push(Source { nom, chemin: profil, firefox: true });
        }
    }
    trouvees
}

/// Profils Chromium : « Default », « Profile 1 »…
fn profils_chromium(dossier: &Path) -> Vec<String> {
    let Ok(entrees) = std::fs::read_dir(dossier) else {
        return Vec::new();
    };
    let mut profils: Vec<String> = entrees
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n == "Default" || n.starts_with("Profile "))
        .collect();
    profils.sort();
    profils
}

/// La sauvegarde de favoris la plus récente d'un profil Firefox.
fn derniere_sauvegarde(profil: &Path) -> Option<PathBuf> {
    std::fs::read_dir(profil.join("bookmarkbackups"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonlz4"))
        .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

/// Lit les favoris d'une source : (titre, adresse), sans doublon.
pub fn lire(source: &Source) -> Result<Vec<(String, String)>, String> {
    let mut favoris = Vec::new();
    if source.firefox {
        favoris = match lire_places(&source.chemin) {
            Ok(f) => f,
            Err(e) => {
                let sauvegarde = derniere_sauvegarde(&source.chemin).ok_or(e)?;
                let octets = std::fs::read(sauvegarde).map_err(|e| e.to_string())?;
                let texte = decompresser_mozlz4(&octets)?;
                let json: Value = serde_json::from_slice(&texte).map_err(|e| e.to_string())?;
                parcourir_firefox(&json, &mut favoris);
                favoris
            }
        };
    } else {
        let octets = std::fs::read(&source.chemin).map_err(|e| e.to_string())?;
        let json: Value = serde_json::from_slice(&octets).map_err(|e| e.to_string())?;
        if let Some(racines) = json.get("roots").and_then(Value::as_object) {
            for racine in racines.values() {
                parcourir_chromium(racine, &mut favoris);
            }
        }
    }
    let mut vus = std::collections::HashSet::new();
    favoris.retain(|(_, url)| vus.insert(url.clone()));
    Ok(favoris)
}

/// Favoris de la base `places.sqlite` d'un profil Firefox, lue sur une copie par `sqlite3`.
fn lire_places(profil: &Path) -> Result<Vec<(String, String)>, String> {
    let base = profil.join("places.sqlite");
    if !base.is_file() {
        return Err("Firefox n'a pas encore de favoris enregistrés".into());
    }
    let copie = std::env::temp_dir().join(format!("osmium-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&copie);
    std::fs::create_dir_all(&copie).map_err(|e| e.to_string())?;
    // Le journal « -wal » contient les favoris les plus récents
    for nom in ["places.sqlite", "places.sqlite-wal"] {
        if profil.join(nom).is_file() {
            std::fs::copy(profil.join(nom), copie.join(nom)).map_err(|e| e.to_string())?;
        }
    }
    let sortie = std::process::Command::new("sqlite3")
        .arg("-json")
        .arg(copie.join("places.sqlite"))
        .arg(
            "SELECT b.title AS titre, p.url AS url FROM moz_bookmarks b \
             JOIN moz_places p ON b.fk = p.id WHERE b.type = 1 ORDER BY b.parent, b.position;",
        )
        .output();
    let _ = std::fs::remove_dir_all(&copie);
    let sortie = sortie.map_err(|_| "outil sqlite3 absent".to_string())?;
    if !sortie.status.success() {
        return Err(String::from_utf8_lossy(&sortie.stderr).trim().to_string());
    }
    if sortie.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(Vec::new()); // aucun favori : sqlite3 n'écrit rien
    }
    let lignes: Vec<Value> = serde_json::from_slice(&sortie.stdout).map_err(|e| e.to_string())?;
    Ok(lignes
        .iter()
        .filter_map(|l| {
            let url = l.get("url")?.as_str().filter(|u| adresse_web(u))?;
            let titre = l
                .get("titre")
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(url);
            Some((titre.to_string(), url.to_string()))
        })
        .collect())
}

fn adresse_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn parcourir_chromium(noeud: &Value, favoris: &mut Vec<(String, String)>) {
    if noeud.get("type").and_then(Value::as_str) == Some("url") {
        if let Some(url) = noeud.get("url").and_then(Value::as_str).filter(|u| adresse_web(u)) {
            let titre = noeud.get("name").and_then(Value::as_str).unwrap_or(url);
            favoris.push((titre.to_string(), url.to_string()));
        }
    }
    if let Some(enfants) = noeud.get("children").and_then(Value::as_array) {
        for enfant in enfants {
            parcourir_chromium(enfant, favoris);
        }
    }
}

fn parcourir_firefox(noeud: &Value, favoris: &mut Vec<(String, String)>) {
    if let Some(url) = noeud.get("uri").and_then(Value::as_str).filter(|u| adresse_web(u)) {
        let titre = noeud
            .get("title")
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(url);
        favoris.push((titre.to_string(), url.to_string()));
    }
    if let Some(enfants) = noeud.get("children").and_then(Value::as_array) {
        for enfant in enfants {
            parcourir_firefox(enfant, favoris);
        }
    }
}

/// Format « mozLz4 » de Firefox : en-tête « mozLz40\0 », taille d'origine (4 octets),
/// puis un bloc LZ4 brut.
fn decompresser_mozlz4(octets: &[u8]) -> Result<Vec<u8>, String> {
    const MAGIQUE: &[u8] = b"mozLz40\0";
    if octets.len() < 12 || &octets[..8] != MAGIQUE {
        return Err("sauvegarde Firefox illisible".into());
    }
    let taille = u32::from_le_bytes([octets[8], octets[9], octets[10], octets[11]]) as usize;
    if taille > 256 * 1024 * 1024 {
        return Err("sauvegarde Firefox trop grande".into());
    }
    decompresser_lz4(&octets[12..], taille)
}

/// Décompression d'un bloc LZ4 (format « block », sans en-tête de trame).
fn decompresser_lz4(entree: &[u8], taille: usize) -> Result<Vec<u8>, String> {
    let abime = || "sauvegarde Firefox abîmée".to_string();
    let mut sortie: Vec<u8> = Vec::with_capacity(taille);
    let mut i = 0;
    let longueur = |i: &mut usize, mut n: usize| -> Result<usize, String> {
        if n == 15 {
            loop {
                let o = *entree.get(*i).ok_or_else(abime)?;
                *i += 1;
                n += o as usize;
                if o != 255 {
                    break;
                }
            }
        }
        Ok(n)
    };
    while i < entree.len() {
        let jeton = entree[i];
        i += 1;
        let litteraux = longueur(&mut i, (jeton >> 4) as usize)?;
        let fin = i.checked_add(litteraux).filter(|f| *f <= entree.len()).ok_or_else(abime)?;
        sortie.extend_from_slice(&entree[i..fin]);
        i = fin;
        if i >= entree.len() {
            break; // dernière séquence : que des littéraux
        }
        if i + 2 > entree.len() {
            return Err(abime());
        }
        let decalage = u16::from_le_bytes([entree[i], entree[i + 1]]) as usize;
        i += 2;
        if decalage == 0 || decalage > sortie.len() {
            return Err(abime());
        }
        let copie = longueur(&mut i, (jeton & 0x0f) as usize)? + 4;
        if sortie.len() + copie > taille {
            return Err(abime());
        }
        let debut = sortie.len() - decalage;
        for k in 0..copie {
            let o = sortie[debut + k];
            sortie.push(o);
        }
    }
    Ok(sortie)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lz4_litteraux_et_copie() {
        // « abcabcabcabc! » : 3 littéraux « abc », copie de 9 au décalage 3, puis « ! »
        let bloc = [0x35, b'a', b'b', b'c', 3, 0, 0x10, b'!'];
        let s = decompresser_lz4(&bloc, 13).unwrap();
        assert_eq!(s, b"abcabcabcabc!");
    }

    #[test]
    fn lz4_refuse_un_bloc_abime() {
        assert!(decompresser_lz4(&[0x35, b'a', b'b', b'c', 9, 0], 20).is_err());
    }

    #[test]
    fn favoris_chromium() {
        let json: Value = serde_json::from_str(
            r#"{"roots":{"bookmark_bar":{"type":"folder","children":[
                {"type":"url","name":"Wiki","url":"https://fr.wikipedia.org/"},
                {"type":"folder","children":[{"type":"url","name":"","url":"https://servo.org/"}]},
                {"type":"url","name":"Interne","url":"chrome://settings"}]}}}"#,
        )
        .unwrap();
        let mut f = Vec::new();
        for r in json["roots"].as_object().unwrap().values() {
            parcourir_chromium(r, &mut f);
        }
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].1, "https://fr.wikipedia.org/");
    }

    #[test]
    fn favoris_firefox() {
        let json: Value = serde_json::from_str(
            r#"{"title":"","children":[{"title":"menu","children":[
                {"title":"Servo","uri":"https://servo.org/"},
                {"title":"Récents","uri":"place:sort=8"}]}]}"#,
        )
        .unwrap();
        let mut f = Vec::new();
        parcourir_firefox(&json, &mut f);
        assert_eq!(f, vec![("Servo".to_string(), "https://servo.org/".to_string())]);
    }
}
