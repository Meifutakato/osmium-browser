/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Pages d'erreur, dans la langue de l'interface.
//!
//! Servo affiche ses propres pages d'erreur, très simples et en anglais
//! (« Could not load the requested page… », « Certificate error »).
//! Quand on en reconnaît une, on la remplace par une version Osmium, en gardant
//! l'adresse de la page (le bouton « Réessayer » recharge le bon site).

use crate::langue::tr;

/// Titre de la page d'erreur réseau de Servo.
pub const TITRE_ERREUR_RESEAU: &str = "Error loading page";
/// Titre de la page d'erreur de certificat de Servo.
pub const TITRE_ERREUR_CERTIFICAT: &str = "Certificate error";

const STYLE: &str = r#"
  html, body { margin: 0; height: 100%; }
  body { font-family: "Noto Sans", "DejaVu Sans", sans-serif; color: #e6e9ff;
         background-color: #0d1233;
         background-image: linear-gradient(180deg, #1c2666 0%, #0d1233 55%, #080b24 100%);
         display: flex; align-items: center; justify-content: center; }
  .boite { max-width: 560px; padding: 36px 40px; border-radius: 22px;
           background-color: #171e47; border: 1px solid #2b3778; }
  .icone { font-size: 46px; color: #9b6bff; margin-bottom: 8px; }
  h1 { margin: 0 0 10px; font-size: 26px; }
  p { color: #c3c9f0; line-height: 1.5; }
  .site { color: #7fd3ff; word-break: break-all; }
  ul { color: #c3c9f0; line-height: 1.6; padding-left: 20px; }
  button { font-size: 16px; padding: 10px 22px; border-radius: 12px; border: 0;
           color: white; background-color: #5b7cff; cursor: pointer; margin: 6px 8px 0 0; }
  button.discret { background-color: #2b3778; }
  .detail { margin-top: 18px; font-size: 12px; color: #8088b8; font-family: monospace;
            word-break: break-all; }
"#;

/// Les textes de la page, traduits, en objet JavaScript `T`.
fn textes(cles: &[(&str, &str)]) -> String {
    let mut objet = serde_json::Map::new();
    for (cle, francais) in cles {
        objet.insert((*cle).to_string(), serde_json::Value::String(tr(francais)));
    }
    serde_json::Value::Object(objet).to_string()
}

/// Remplace la page d'erreur réseau de Servo par la page Osmium.
pub fn script_erreur_reseau() -> String {
    let t = textes(&[
        ("impossible", "Impossible d'afficher cette page"),
        ("pasCharge", "Le site n'a pas pu être chargé."),
        ("introuvable", "Adresse introuvable"),
        ("introuvableExp", "Ce site n'existe pas ou l'adresse contient une faute de frappe."),
        ("refusee", "Connexion refusée"),
        ("refuseeExp", "Le site existe, mais il refuse la connexion pour le moment."),
        ("lent", "Le site met trop de temps à répondre"),
        ("lentExp", "Le site est peut-être surchargé ou ta connexion est lente."),
        ("coupe", "Pas de connexion au site"),
        ("coupeExp", "Vérifie que le Wi-Fi ou le câble est bien branché, puis réessaie."),
        ("erreur", "Erreur"),
        ("conseil1", "Vérifie l'adresse dans la barre en haut."),
        ("conseil2", "Vérifie ta connexion Internet."),
        ("conseil3", "Réessaie dans quelques instants."),
        ("reessayer", "Réessayer"),
        ("precedente", "Page précédente"),
        ("detail", "Détail technique :"),
    ]);
    format!(
        r#"(() => {{
    const T = {t};
    const brut = (document.body && document.body.innerText) || "";
    const raison = brut.replace("Could not load the requested page:", "").trim();
    const r = raison.toLowerCase();
    let titre = T.impossible;
    let explication = T.pasCharge;
    if (r.includes("dns") || r.includes("lookup") || r.includes("not known") || r.includes("resolve")) {{
        titre = T.introuvable; explication = T.introuvableExp;
    }} else if (r.includes("refused")) {{
        titre = T.refusee; explication = T.refuseeExp;
    }} else if (r.includes("timed out") || r.includes("timeout")) {{
        titre = T.lent; explication = T.lentExp;
    }} else if (r.includes("sendrequest") || r.includes("connect") || r.includes("network")) {{
        titre = T.coupe; explication = T.coupeExp;
    }}
    const site = location.host || location.href;
    document.title = T.erreur + " — " + site;
    document.head.innerHTML = '<meta charset="utf-8"><title></title><style>{style}</style>';
    document.querySelector("title").textContent = document.title;
    document.body.innerHTML = `
      <div class="boite">
        <div class="icone">⚠</div>
        <h1></h1>
        <p class="site"></p>
        <p class="explication"></p>
        <ul><li class="c1"></li><li class="c2"></li><li class="c3"></li></ul>
        <button class="reessayer" onclick="location.reload()"></button>
        <button class="discret precedente" onclick="history.back()"></button>
        <div class="detail"></div>
      </div>`;
    const mettre = (sel, texte) => {{ document.querySelector(sel).textContent = texte; }};
    mettre("h1", titre);
    mettre(".site", site);
    mettre(".explication", explication);
    mettre(".c1", T.conseil1); mettre(".c2", T.conseil2); mettre(".c3", T.conseil3);
    mettre(".reessayer", T.reessayer);
    mettre(".precedente", T.precedente);
    mettre(".detail", T.detail + " " + raison);
}})()"#,
        style = STYLE.replace('\n', " ").replace('\'', "\\'")
    )
}

/// Traduit la page d'erreur de certificat de Servo, sans toucher à ses boutons
/// (le bouton « Autoriser » doit garder son fonctionnement).
pub fn script_erreur_certificat() -> String {
    let t = textes(&[
        ("titre", "Connexion non sécurisée"),
        ("explication", "Le certificat de sécurité de ce site n'est pas valide. Quelqu'un pourrait essayer d'intercepter ce que tu envoies (mots de passe, cartes bancaires…)."),
        ("retour", "Revenir en arrière (conseillé)"),
        ("continuer", "Continuer quand même (temporairement)"),
    ]);
    format!(
        r#"(() => {{
    const T = {t};
    document.title = T.titre;
    const style = document.createElement("style");
    style.textContent = '{style} body {{ flex-direction: column; }} body > * {{ max-width: 560px; }}';
    document.head.appendChild(style);
    const raison = document.querySelector("p");
    const titre = document.createElement("h1");
    titre.textContent = "⚠ " + T.titre;
    const explication = document.createElement("p");
    explication.textContent = T.explication;
    document.body.insertBefore(explication, document.body.firstChild);
    document.body.insertBefore(titre, document.body.firstChild);
    if (raison) {{ raison.className = "detail"; }}
    const retour = document.getElementById("leave");
    if (retour) {{ retour.textContent = T.retour; }}
    const autoriser = document.getElementById("allow");
    if (autoriser) {{ autoriser.textContent = T.continuer; autoriser.className = "discret"; }}
    const octets = document.getElementById("bytes");
    if (octets) {{ octets.className = "detail"; }}
}})()"#,
        style = STYLE.replace('\n', " ").replace('\'', "\\'")
    )
}
