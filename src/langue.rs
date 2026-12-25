//! Langues de l'interface.
//!
//! Le texte français sert de clé (comme gettext) : dans le code, on écrit `tr("Fermer")` ; le fichier
//! `langues/en.json` contient `{"Fermer": "Close", …}`. Une phrase absente d'une langue s'affiche en
//! anglais, puis en français : rien ne casse quand on ajoute une phrase sans la traduire tout de suite.
//!
//! Variables : `trf("« {nom} » est installée", &[("nom", &nom)])` — la traduction garde `{nom}`.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// Langues proposées : code, nom dans la langue elle-même.
/// Les langues qui s'écrivent de droite à gauche (arabe, hébreu, persan) viendront plus tard :
/// la bibliothèque de l'interface (egui) ne sait pas encore les afficher correctement.
pub const LANGUES: &[(&str, &str)] = &[
    ("fr", "Français"),
    ("en", "English"),
    ("es", "Español"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("tr", "Türkçe"),
    ("zh", "中文（简体）"),
    ("ja", "日本語"),
    ("ko", "한국어"),
];

fn fichier(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => include_str!("../langues/en.json"),
        "es" => include_str!("../langues/es.json"),
        "de" => include_str!("../langues/de.json"),
        "it" => include_str!("../langues/it.json"),
        "pt" => include_str!("../langues/pt.json"),
        "nl" => include_str!("../langues/nl.json"),
        "pl" => include_str!("../langues/pl.json"),
        "ru" => include_str!("../langues/ru.json"),
        "uk" => include_str!("../langues/uk.json"),
        "tr" => include_str!("../langues/tr.json"),
        "zh" => include_str!("../langues/zh.json"),
        "ja" => include_str!("../langues/ja.json"),
        "ko" => include_str!("../langues/ko.json"),
        _ => return None,
    })
}

type Table = HashMap<String, String>;

fn tables() -> &'static HashMap<&'static str, Table> {
    static TABLES: OnceLock<HashMap<&'static str, Table>> = OnceLock::new();
    TABLES.get_or_init(|| {
        LANGUES
            .iter()
            .filter_map(|(code, _)| {
                let texte = fichier(code)?;
                match serde_json::from_str::<Table>(texte) {
                    Ok(t) => Some((*code, t)),
                    Err(e) => {
                        tracing::warn!("langue {code} illisible : {e}");
                        None
                    }
                }
            })
            .collect()
    })
}

static ACTUELLE: RwLock<String> = RwLock::new(String::new());

/// La langue du système (LANGUAGE, LC_ALL, LC_MESSAGES, LANG), si on la connaît ; sinon l'anglais.
pub fn systeme() -> String {
    for variable in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(valeur) = std::env::var(variable) else {
            continue;
        };
        // LANGUAGE peut contenir une liste : « fr:en »
        for morceau in valeur.split(':') {
            let code: String = morceau
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect::<String>()
                .to_lowercase();
            if code.is_empty() || code == "c" || code == "posix" {
                continue;
            }
            if LANGUES.iter().any(|(c, _)| *c == code) {
                return code;
            }
        }
    }
    "en".to_string()
}

/// Choisit la langue : celle des Paramètres, ou celle du système (None).
pub fn choisir(code: Option<&str>) {
    let code = code
        .filter(|c| LANGUES.iter().any(|(x, _)| x == c))
        .map(str::to_string)
        .unwrap_or_else(systeme);
    if let Ok(mut l) = ACTUELLE.write() {
        *l = code;
    }
}

/// Code de la langue en cours (« fr », « en »…).
pub fn actuelle() -> String {
    let l = ACTUELLE.read().map(|l| l.clone()).unwrap_or_default();
    if l.is_empty() { systeme() } else { l }
}

/// Le texte dans la langue en cours (le français sert de clé).
pub fn tr(francais: &str) -> String {
    let code = actuelle();
    if code == "fr" {
        return francais.to_string();
    }
    let t = tables();
    t.get(code.as_str())
        .and_then(|table| table.get(francais))
        .or_else(|| t.get("en").and_then(|table| table.get(francais)))
        .cloned()
        .unwrap_or_else(|| francais.to_string())
}

/// Comme `tr`, puis remplace les `{nom}` par leurs valeurs.
pub fn trf(francais: &str, valeurs: &[(&str, &str)]) -> String {
    let mut texte = tr(francais);
    for (cle, valeur) in valeurs {
        texte = texte.replace(&format!("{{{cle}}}"), valeur);
    }
    texte
}

/// Langue pour les sites web (en-tête Accept-Language de Servo) : « fr-FR », « en-US »…
pub fn pour_les_sites(code: &str) -> String {
    match code {
        "fr" => "fr-FR",
        "en" => "en-US",
        "es" => "es-ES",
        "de" => "de-DE",
        "it" => "it-IT",
        "pt" => "pt-PT",
        "nl" => "nl-NL",
        "pl" => "pl-PL",
        "ru" => "ru-RU",
        "uk" => "uk-UA",
        "tr" => "tr-TR",
        "zh" => "zh-CN",
        "ja" => "ja-JP",
        "ko" => "ko-KR",
        autre => autre,
    }
    .to_string()
}

/// Police à charger pour afficher l'interface dans cette langue (chinois, japonais, coréen) :
/// chemin du fichier et numéro de la police dans le fichier .ttc de Noto Sans CJK.
pub fn police_necessaire(code: &str) -> Option<(std::path::PathBuf, u32)> {
    let index = match code {
        "ja" => 0,
        "ko" => 1,
        "zh" => 2,
        _ => return None,
    };
    [
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJKsc-Regular.otf",
    ]
    .iter()
    .map(std::path::PathBuf::from)
    .find(|p| p.exists())
    .map(|p| {
        let i = if p.extension().is_some_and(|e| e == "ttc") { index } else { 0 };
        (p, i)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_langues_se_lisent() {
        for (code, _) in LANGUES.iter().filter(|(c, _)| *c != "fr") {
            let texte = fichier(code).expect("fichier manquant");
            let table: Table = serde_json::from_str(texte).unwrap_or_else(|e| panic!("{code} : {e}"));
            // Chaque traduction garde les mêmes variables que le français
            for (fr, traduit) in &table {
                for morceau in fr.split('{').skip(1) {
                    if let Some(var) = morceau.split('}').next() {
                        if !var.is_empty() && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                            assert!(traduit.contains(&format!("{{{var}}}")), "{code} : « {traduit} » perd {{{var}}}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn repli_sur_le_francais() {
        choisir(Some("fr"));
        assert_eq!(tr("Phrase inconnue"), "Phrase inconnue");
        choisir(Some("en"));
        assert_eq!(tr("Phrase inconnue"), "Phrase inconnue");
        assert_eq!(trf("{n} x", &[("n", "3")]), "3 x");
    }
}
