/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Favoris et historique, enregistrés dans
//! `~/.local/share/osmium-browser/donnees.json`.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing::warn;
use url::Url;

/// Nombre maximum de pages gardées dans l'historique.
const TAILLE_MAX_HISTORIQUE: usize = 2000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Favori {
    pub url: String,
    pub titre: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visite {
    pub url: String,
    pub titre: String,
    /// Secondes depuis le 1er janvier 1970.
    pub date: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Donnees {
    #[serde(default)]
    pub favoris: Vec<Favori>,
    /// Du plus ancien au plus récent.
    #[serde(default)]
    pub historique: Vec<Visite>,
    /// Onglets ouverts à la dernière fermeture (restaurés au démarrage).
    #[serde(default)]
    pub session: Vec<String>,
    #[serde(default)]
    pub session_onglet_actif: usize,
    /// Moteur de recherche choisi (identifiant de MOTEURS).
    #[serde(default = "moteur_par_defaut")]
    pub moteur: String,
    /// Rouvrir les onglets de la dernière fois au démarrage.
    #[serde(default = "vrai")]
    pub restaurer_onglets: bool,
    /// Vidéos YouTube lues par le lecteur Osmium (mpv + yt-dlp).
    #[serde(default = "vrai")]
    pub lecteur_video: bool,
    /// Langue de l'interface choisie dans les Paramètres (None : celle du système).
    #[serde(default)]
    pub langue: Option<String>,
    /// Premier lancement guidé déjà vu. Absent d'un fichier existant : vrai (on ne
    /// le montre pas aux personnes qui utilisent déjà le navigateur) ; sans fichier : faux.
    #[serde(default = "vrai")]
    pub accueil_fait: bool,
}

impl Default for Donnees {
    fn default() -> Self {
        Self {
            favoris: Vec::new(),
            historique: Vec::new(),
            session: Vec::new(),
            session_onglet_actif: 0,
            moteur: moteur_par_defaut(),
            restaurer_onglets: true,
            lecteur_video: true,
            langue: None,
            accueil_fait: false,
        }
    }
}

fn moteur_par_defaut() -> String {
    "duckduckgo".to_string()
}

fn vrai() -> bool {
    true
}

/// Moteurs de recherche proposés : (identifiant, nom, adresse, paramètre de la recherche).
pub const MOTEURS: &[(&str, &str, &str, &str)] = &[
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/", "q"),
    ("qwant", "Qwant (France)", "https://www.qwant.com/", "q"),
    (
        "ecosia",
        "Ecosia (Allemagne)",
        "https://www.ecosia.org/search",
        "q",
    ),
    (
        "startpage",
        "Startpage (Pays-Bas)",
        "https://www.startpage.com/do/search",
        "query",
    ),
    (
        "brave",
        "Brave Search",
        "https://search.brave.com/search",
        "q",
    ),
    ("google", "Google", "https://www.google.com/search", "q"),
];

/// (adresse, paramètre) du moteur choisi, DuckDuckGo si l'identifiant est inconnu.
pub fn moteur(id: &str) -> (&'static str, &'static str) {
    let (_, _, adresse, parametre) = MOTEURS.iter().find(|m| m.0 == id).unwrap_or(&MOTEURS[0]);
    (*adresse, *parametre)
}

impl Donnees {
    fn chemin() -> Option<PathBuf> {
        Some(
            dirs::data_dir()?
                .join("osmium-browser")
                .join("donnees.json"),
        )
    }

    /// Charge les données, ou renvoie des données vides si le fichier n'existe pas.
    pub fn charger() -> Self {
        let Some(chemin) = Self::chemin() else {
            return Self::default();
        };
        match fs::read_to_string(&chemin) {
            Ok(texte) => serde_json::from_str(&texte).unwrap_or_else(|erreur| {
                warn!(?erreur, "donnees.json illisible, on repart de zéro");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    /// Enregistre sur le disque (fichier temporaire puis renommage, pour ne jamais
    /// laisser un fichier à moitié écrit).
    pub fn sauvegarder(&self) {
        let Some(chemin) = Self::chemin() else {
            return;
        };
        let resultat = (|| -> std::io::Result<()> {
            if let Some(dossier) = chemin.parent() {
                fs::create_dir_all(dossier)?;
            }
            let temporaire = chemin.with_extension("json.tmp");
            fs::write(&temporaire, serde_json::to_string(self)?)?;
            fs::rename(&temporaire, &chemin)
        })();
        if let Err(erreur) = resultat {
            warn!(
                ?erreur,
                "Impossible d'enregistrer les favoris et l'historique"
            );
        }
    }

    /// Seules les vraies pages web vont dans l'historique.
    fn a_enregistrer(url: &Url) -> bool {
        matches!(url.scheme(), "http" | "https" | "file") && !crate::accueil::est_accueil(url)
    }

    /// Ajoute une page visitée. Renvoie `true` si l'historique a changé.
    pub fn ajouter_visite(&mut self, url: &Url, titre: Option<String>) -> bool {
        if !Self::a_enregistrer(url) {
            return false;
        }
        let url = url.to_string();
        let titre = titre.unwrap_or_default();
        // Rechargement de la même page : on met juste à jour le titre.
        if let Some(derniere) = self.historique.last_mut() {
            if derniere.url == url {
                if !titre.is_empty() {
                    derniere.titre = titre;
                }
                return true;
            }
        }
        self.historique.push(Visite {
            url,
            titre,
            date: maintenant(),
        });
        if self.historique.len() > TAILLE_MAX_HISTORIQUE {
            let en_trop = self.historique.len() - TAILLE_MAX_HISTORIQUE;
            self.historique.drain(..en_trop);
        }
        true
    }

    /// Le titre d'une page arrive souvent après son chargement.
    pub fn mettre_a_jour_titre(&mut self, url: &Url, titre: &str) -> bool {
        let url = url.as_str();
        let mut change = false;
        if let Some(visite) = self.historique.iter_mut().rev().find(|v| v.url == url) {
            if visite.titre != titre {
                visite.titre = titre.to_string();
                change = true;
            }
        }
        change
    }

    pub fn effacer_historique(&mut self) {
        self.historique.clear();
    }

    pub fn est_favori(&self, url: &str) -> bool {
        self.favoris.iter().any(|f| f.url == url)
    }

    /// Ajoute la page aux favoris, ou l'enlève si elle y est déjà.
    pub fn basculer_favori(&mut self, url: &Url, titre: Option<String>) {
        let url = url.to_string();
        if self.est_favori(&url) {
            self.supprimer_favori(&url);
        } else {
            let titre = titre
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| url.clone());
            self.favoris.push(Favori { url, titre });
        }
    }

    /// Ajoute des favoris importés (titre, adresse) ; rend le nombre de nouveaux.
    pub fn ajouter_favoris(&mut self, favoris: Vec<(String, String)>) -> usize {
        let mut ajoutes = 0;
        for (titre, url) in favoris {
            if !self.est_favori(&url) {
                self.favoris.push(Favori { url, titre });
                ajoutes += 1;
            }
        }
        ajoutes
    }

    pub fn supprimer_favori(&mut self, url: &str) {
        self.favoris.retain(|f| f.url != url);
    }
}

fn maintenant() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historique_sans_doublon_consecutif() {
        let mut d = Donnees::default();
        let url = Url::parse("https://servo.org/").unwrap();
        d.ajouter_visite(&url, None);
        d.ajouter_visite(&url, Some("Servo".into()));
        assert_eq!(d.historique.len(), 1);
        assert_eq!(d.historique[0].titre, "Servo");
    }

    #[test]
    fn favori_bascule() {
        let mut d = Donnees::default();
        let url = Url::parse("https://servo.org/").unwrap();
        d.basculer_favori(&url, Some("Servo".into()));
        assert!(d.est_favori("https://servo.org/"));
        d.basculer_favori(&url, None);
        assert!(!d.est_favori("https://servo.org/"));
    }
}

/// L'adresse sans identifiant ni mot de passe (`https://nom:motdepasse@site/` → `https://site/`).
/// Après une connexion à un site protégé, Servo garde ces informations dans l'adresse :
/// on ne doit jamais les afficher ni les enregistrer (historique, favoris, session).
pub fn sans_identifiants(mut url: url::Url) -> url::Url {
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}
