/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Page « Ce qui ne marche pas encore » (Paramètres), dans la langue de l'interface.
//! Fichier généré dans `~/.local/share/osmium-browser/limites.html`.

use std::path::PathBuf;

use url::Url;

use crate::langue::tr;

fn chemin() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("osmium-browser")
        .join("limites.html")
}

/// Échappe le texte pour le HTML.
fn html(texte: &str) -> String {
    texte.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// (titre, explication) de chaque limite connue.
fn limites() -> Vec<(String, String)> {
    vec![
        (
            tr("Vidéos YouTube"),
            tr("Servo ne sait pas encore les lire : elles s'ouvrent dans le lecteur Osmium (mpv)."),
        ),
        (
            tr("Netflix, Disney+, Spotify… (contenus protégés)"),
            tr("Impossible pour l'instant : ces services exigent un module de protection (DRM) que Servo n'a pas."),
        ),
        (
            tr("Affichage de certains sites"),
            tr("Servo est encore en développement : quelques pages s'affichent mal (icônes manquantes, cadres mal placés), surtout les très gros sites."),
        ),
        (
            tr("Extensions"),
            tr("Pas encore d'extensions (bloqueur de publicités, gestionnaire de mots de passe…)."),
        ),
        (
            tr("Mots de passe"),
            tr("Le navigateur ne retient pas encore les mots de passe des sites."),
        ),
        (
            tr("Impression"),
            tr("Imprimer une page ou l'enregistrer en PDF n'est pas encore possible."),
        ),
        (
            tr("Synchronisation"),
            tr("Pas de synchronisation des favoris entre plusieurs appareils."),
        ),
        (
            tr("Langues écrites de droite à gauche"),
            tr("L'arabe, l'hébreu et le persan ne sont pas encore proposés pour l'interface (les sites dans ces langues s'affichent normalement)."),
        ),
    ]
}

/// Écrit la page et rend son adresse.
pub fn generer() -> Option<Url> {
    let chemin = chemin();
    let _ = std::fs::create_dir_all(chemin.parent()?);
    let mut liste = String::new();
    for (titre, texte) in limites() {
        liste.push_str(&format!(
            "<li><strong>{}</strong><span>{}</span></li>\n",
            html(&titre),
            html(&texte)
        ));
    }
    let page = format!(
        r#"<!DOCTYPE html>
<html lang="{langue}">
<head>
<meta charset="utf-8">
<title>{titre}</title>
<style>
  body {{
    margin: 0; padding: 48px 24px; min-height: 100vh; box-sizing: border-box;
    font-family: "Inter", "Noto Sans", "Noto Sans CJK JP", "DejaVu Sans", sans-serif;
    color: #e6e9ff; background-color: #0d1233;
    background-image: linear-gradient(180deg, #1c2666 0%, #0d1233 55%, #080b24 100%);
  }}
  main {{ max-width: 720px; margin: 0 auto; }}
  h1 {{ font-weight: 600; font-size: 30px; margin: 0 0 8px; }}
  p {{ color: #9aa3d6; line-height: 1.5; }}
  ul {{ list-style: none; padding: 0; margin: 28px 0; }}
  li {{
    display: block; padding: 16px 20px; margin-bottom: 12px; border-radius: 14px;
    background: #171e47; border: 1px solid #1f295c;
  }}
  strong {{ display: block; font-size: 17px; margin-bottom: 6px; }}
  span {{ display: block; color: #9aa3d6; line-height: 1.45; }}
</style>
</head>
<body>
<main>
<h1>{titre}</h1>
<p>{intro}</p>
<ul>
{liste}</ul>
<p>{secours}</p>
<p>{fin}</p>
</main>
</body>
</html>
"#,
        langue = crate::langue::actuelle(),
        titre = html(&tr("Ce qui ne marche pas encore")),
        intro = html(&tr("Osmium Browser utilise Servo, un moteur européen encore jeune. Voici ses limites connues, pour ne pas être surpris.")),
        secours = html(&tr("Si le navigateur plante au démarrage, il passe tout seul en mode de secours graphique (réglable dans ⚙ Paramètres).")),
        fin = html(&tr("Cette liste raccourcit à chaque mise à jour.")),
    );
    std::fs::write(&chemin, page).ok()?;
    Url::from_file_path(&chemin).ok()
}
