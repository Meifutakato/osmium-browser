/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Page « Nouvel onglet » d'Osmium et icônes des sites (favicons).
//!
//! La page d'accueil est un fichier HTML généré dans
//! `~/.local/share/osmium-browser/accueil.html`, recréé quand les favoris changent.
//! Les favicons sont enregistrées en PNG dans `~/.local/share/osmium-browser/favicons/`.

use crate::langue::{tr, trf};
use std::fs;
use std::path::PathBuf;

use servo::{Image, PixelFormat};
use url::Url;

use crate::donnees::Donnees;

fn dossier() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("osmium-browser")
}

fn chemin_page() -> PathBuf {
    dossier().join("accueil.html")
}

/// Adresse de la page « Nouvel onglet ».
pub fn url() -> Url {
    Url::from_file_path(chemin_page()).expect("Chemin de la page d'accueil invalide")
}

/// Cette adresse est-elle la page « Nouvel onglet » ?
pub fn est_accueil(url: &Url) -> bool {
    *url == self::url()
}

/// Fichier PNG de l'icône d'un site.
pub fn chemin_favicon(hote: &str) -> PathBuf {
    let nom: String = hote
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dossier().join("favicons").join(format!("{nom}.png"))
}

/// Convertit une image de Servo en pixels RGBA (largeur, hauteur, octets).
pub fn image_en_rgba(image: &Image) -> (u32, u32, Vec<u8>) {
    let donnees = image.data();
    let rgba: Vec<u8> = match image.format {
        PixelFormat::K8 => donnees.iter().flat_map(|&k| [k, k, k, 255]).collect(),
        PixelFormat::KA8 => donnees
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        PixelFormat::RGB8 => donnees
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        PixelFormat::RGBA8 => donnees.to_vec(),
        PixelFormat::BGRA8 => donnees
            .chunks_exact(4)
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect(),
    };
    (image.width, image.height, rgba)
}

/// Enregistre l'icône d'un site sur le disque.
pub fn enregistrer_favicon(hote: &str, image: &Image) {
    let (largeur, hauteur, rgba) = image_en_rgba(image);
    let Some(png) = image::RgbaImage::from_raw(largeur, hauteur, rgba) else {
        return;
    };
    let chemin = chemin_favicon(hote);
    if let Some(parent) = chemin.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = png.save_with_format(&chemin, image::ImageFormat::Png);
}

/// Échappe un texte pour l'insérer dans du HTML.
fn html(texte: &str) -> String {
    texte
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// (Re)crée la page « Nouvel onglet » avec les favoris en tuiles.
pub fn generer(donnees: &Donnees) {
    let mut tuiles = String::new();
    for favori in &donnees.favoris {
        let Ok(url) = Url::parse(&favori.url) else {
            continue;
        };
        let hote = url.host_str().unwrap_or("");
        let initiale = favori
            .titre
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "•".to_string());
        let favicon = chemin_favicon(hote);
        let icone = if favicon.exists() {
            match Url::from_file_path(&favicon) {
                Ok(src) => format!("<img src=\"{}\" alt=\"\">", html(src.as_str())),
                Err(_) => format!("<span>{}</span>", html(&initiale)),
            }
        } else {
            format!("<span>{}</span>", html(&initiale))
        };
        let titre: String = favori.titre.chars().take(24).collect();
        tuiles.push_str(&format!(
            "<a class=\"tuile\" href=\"{href}\" title=\"{href}\"><div class=\"icone\">{icone}</div><div class=\"nom\">{titre}</div></a>\n",
            href = html(url.as_str()),
            titre = html(&titre),
        ));
    }
    let favoris = if tuiles.is_empty() {
        format!(
            "<p class=\"vide\">{}</p>",
            html(&tr("Ajoute des sites en favoris avec ★ (Ctrl+D) : ils apparaîtront ici."))
        )
    } else {
        format!("<div class=\"tuiles\">{tuiles}</div>")
    };

    let page = PAGE
        .replace("{{LOGO}}", include_str!("../data/osmium-browser.svg"))
        .replace("{{FAVORIS}}", &favoris)
        .replace(
            "{{MOTEUR}}",
            &html(crate::donnees::moteur(&donnees.moteur).0),
        )
        .replace("{{PARAMETRE}}", crate::donnees::moteur(&donnees.moteur).1)
        .replace("{{LANGUE}}", &crate::langue::actuelle())
        .replace("{{TITRE}}", &html(&tr("Nouvel onglet")))
        .replace(
            "{{RECHERCHER}}",
            &html(&trf("Rechercher avec {moteur}", &[("moteur", "\u{1}")])).replace('\u{1}', "{{NOM_MOTEUR}}"),
        )
        .replace(
            "{{NOM_MOTEUR}}",
            &html(
                crate::donnees::MOTEURS
                    .iter()
                    .find(|m| m.0 == donnees.moteur)
                    .map_or("DuckDuckGo", |m| m.1.split(" (").next().unwrap_or(m.1)),
            ),
        );
    let _ = fs::create_dir_all(dossier());
    let _ = fs::write(chemin_page(), page);
}

const PAGE: &str = r#"<!DOCTYPE html>
<html lang="{{LANGUE}}">
<head>
<meta charset="utf-8">
<title>{{TITRE}}</title>
<style>
  html, body { margin: 0; height: 100%; }
  body {
    font-family: "Inter", "Noto Sans", "DejaVu Sans", sans-serif;
    color: #e6e9ff;
    /* Dégradé simple (vertical) : le dégradé radial s'affichait trop clair dans Servo */
    background-color: #0d1233;
    background-image: linear-gradient(180deg, #1c2666 0%, #0d1233 55%, #080b24 100%);
    min-height: 100%;
    display: flex; flex-direction: column; align-items: center;
  }
  .haut { margin-top: 12vh; display: flex; flex-direction: column; align-items: center; }
  .logo svg { width: 96px; height: 96px; }
  h1 { font-weight: 600; font-size: 34px; margin: 14px 0 26px; letter-spacing: 0.5px; }
  h1 span { color: #9b6bff; }
  form { width: min(640px, 86vw); }
  input {
    width: 100%; box-sizing: border-box; padding: 16px 22px; font-size: 18px;
    color: #e6e9ff; background: #171e47; border: 1px solid #2b3778; border-radius: 28px;
    outline: none;
  }
  input:focus { border-color: #5b7cff; }
  input::placeholder { color: #9aa3d6; }
  .tuiles {
    margin-top: 44px; display: flex; flex-wrap: wrap; gap: 18px;
    width: min(760px, 90vw); justify-content: center;
  }
  .tuile {
    display: flex; flex-direction: column; align-items: center; gap: 10px;
    width: 112px; box-sizing: border-box; padding: 16px 8px; border-radius: 18px; text-decoration: none; color: #e6e9ff;
    background-color: #171e47; border: 1px solid #1f295c;
  }
  .tuile:hover { border-color: #5b7cff; background: #1f295c; }
  .icone {
    width: 48px; height: 48px; border-radius: 14px; display: flex;
    align-items: center; justify-content: center;
    background-color: #6a74ff;
    background-image: linear-gradient(135deg, #5b7cff, #9b6bff);
    font-size: 22px; font-weight: 700; color: white; overflow: hidden;
  }
  .icone img { width: 32px; height: 32px; }
  .nom { font-size: 13px; text-align: center; max-width: 100px;
         white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .vide { margin-top: 44px; color: #9aa3d6; }
</style>
</head>
<body>
  <div class="haut">
    <div class="logo">{{LOGO}}</div>
    <h1>Osmium <span>Browser</span></h1>
    <form action="{{MOTEUR}}" method="get">
      <input name="{{PARAMETRE}}" placeholder="{{RECHERCHER}}" autofocus autocomplete="off">
    </form>
  </div>
  {{FAVORIS}}
</body>
</html>
"#;
