/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Mode de secours graphique : affichage par le processeur (Mesa llvmpipe) au lieu de la
//! carte graphique, pour les pilotes qui font planter le navigateur.
//!
//! - Un fichier « démarrage en cours » est posé au lancement et retiré quand le navigateur
//!   a tourné quelques secondes (ou à sa fermeture normale). S'il est encore là au lancement
//!   suivant, le démarrage précédent a planté : le mode de secours s'active tout seul.
//! - Le mode reste actif (fichier `secours-graphique`) jusqu'à ce qu'on le retire dans les
//!   Paramètres. `osmium-browser --secours` l'active pour un seul lancement.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::langue::tr;

/// Temps de fonctionnement après lequel le démarrage est considéré comme réussi.
const DUREE_DEMARRAGE: Duration = Duration::from_secs(8);

static ACTIF: AtomicBool = AtomicBool::new(false);
static FINI: AtomicBool = AtomicBool::new(false);
static ETAT: Mutex<Option<(PathBuf, Instant, Option<String>)>> = Mutex::new(None);

fn dossier() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("osmium-browser")
}

fn drapeau() -> PathBuf {
    dossier().join("secours-graphique")
}

/// À appeler au tout début du programme, avant de créer la fenêtre (un seul fil d'exécution).
/// `nom` : « navigateur » ou l'identifiant de l'application web.
pub fn preparer(force: bool, nom: &str) {
    let dossier = dossier();
    let _ = std::fs::create_dir_all(&dossier);
    let nom: String = nom.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let marqueur = dossier.join(format!("demarrage-{nom}"));
    let mut message = None;
    if marqueur.exists() && !drapeau().exists() {
        let _ = std::fs::write(drapeau(), "");
        message = Some(tr(
            "Le dernier démarrage a échoué : mode de secours graphique activé (affichage plus lent). Tu peux le retirer dans ⚙ Paramètres.",
        ));
    }
    let _ = std::fs::write(&marqueur, "");
    let actif = force || drapeau().exists() || std::env::var_os("LIBGL_ALWAYS_SOFTWARE").is_some();
    if actif {
        // SAFETY : appelé au début de main, avant la création de tout autre fil d'exécution.
        unsafe {
            std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
            if std::env::var_os("GALLIUM_DRIVER").is_none() {
                std::env::set_var("GALLIUM_DRIVER", "llvmpipe");
            }
        }
    }
    ACTIF.store(actif, Ordering::Relaxed);
    if let Ok(mut etat) = ETAT.lock() {
        *etat = Some((marqueur, Instant::now(), message));
    }
}

/// Message à afficher une fois la fenêtre ouverte (mode de secours activé tout seul).
pub fn message() -> Option<String> {
    ETAT.lock().ok()?.as_mut()?.2.take()
}

/// Appelé à chaque image dessinée : après quelques secondes, le démarrage a réussi.
pub fn image_dessinee() {
    if FINI.load(Ordering::Relaxed) {
        return;
    }
    let reussi = ETAT
        .lock()
        .ok()
        .and_then(|e| e.as_ref().map(|(_, debut, _)| debut.elapsed() >= DUREE_DEMARRAGE))
        .unwrap_or(false);
    if reussi {
        demarrage_reussi();
    }
}

/// Fermeture normale, ou démarrage réussi : retire le fichier « démarrage en cours ».
pub fn demarrage_reussi() {
    if FINI.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some((marqueur, _, _)) = ETAT.lock().ok().and_then(|e| e.clone()) {
        let _ = std::fs::remove_file(marqueur);
    }
}

/// Le mode de secours est-il actif pour ce lancement ?
pub fn actif() -> bool {
    ACTIF.load(Ordering::Relaxed)
}

/// Le mode de secours est-il enregistré pour les prochains lancements ?
pub fn enregistre() -> bool {
    drapeau().exists()
}

/// Paramètres : garder ou retirer le mode de secours (pris en compte au prochain lancement).
pub fn enregistrer(oui: bool) {
    if oui {
        let _ = std::fs::create_dir_all(dossier());
        let _ = std::fs::write(drapeau(), "");
    } else {
        let _ = std::fs::remove_file(drapeau());
    }
}
