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

#[derive(Default, Serialize, Deserialize)]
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
