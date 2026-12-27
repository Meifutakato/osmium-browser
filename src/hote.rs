/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Programmes de l'ordinateur (mpv, notify-send, xdg-settings…), y compris depuis la
//! version Flatpak : dans son bac à sable, ils sont lancés sur le système avec
//! `flatpak-spawn --host` (autorisation donnée par notre dépôt Flatpak).

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Identifiant Flatpak si le navigateur tourne dans un Flatpak.
pub fn flatpak() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty())
}

/// Commande à lancer sur le système (hors du bac à sable Flatpak).
pub fn commande(programme: &str) -> Command {
    if flatpak().is_some() {
        let mut c = Command::new("flatpak-spawn");
        c.arg("--host").arg(programme);
        c
    } else {
        Command::new(programme)
    }
}

/// Le programme est-il installé sur le système ?
pub fn present(programme: &str) -> bool {
    if flatpak().is_some() {
        return Command::new("flatpak-spawn")
            .args(["--host", "sh", "-c", "command -v \"$1\"", "sh", programme])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    }
    std::env::var_os("PATH").is_some_and(|chemins| {
        std::env::split_paths(&chemins).any(|dossier| dossier.join(programme).is_file())
    })
}

/// Dossier des données du système (`~/.local/share`), même depuis le Flatpak
/// (dont le dossier de données est `~/.var/app/<id>/data`).
pub fn donnees_du_systeme() -> Option<PathBuf> {
    if flatpak().is_some() {
        return Some(dirs::home_dir()?.join(".local/share"));
    }
    dirs::data_dir()
}

/// Ligne `Exec=` pour lancer le navigateur depuis le menu d'applications.
pub fn executable_pour_le_menu() -> Option<String> {
    if let Some(id) = flatpak() {
        return Some(format!("flatpak run --command=osmium-browser {id}"));
    }
    Some(std::env::current_exe().ok()?.to_string_lossy().into_owned())
}
