/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Pages d'erreur en français.
//!
//! Servo affiche ses propres pages d'erreur, très simples et en anglais
//! (« Could not load the requested page… », « Certificate error »).
//! Quand on en reconnaît une, on la remplace par une version Osmium, en gardant
//! l'adresse de la page (le bouton « Réessayer » recharge le bon site).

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

/// Remplace la page d'erreur réseau de Servo par la page Osmium.
pub fn script_erreur_reseau() -> String {
    format!(
        r#"(() => {{
    const brut = (document.body && document.body.innerText) || "";
    const raison = brut.replace("Could not load the requested page:", "").trim();
    const r = raison.toLowerCase();
    let titre = "Impossible d'afficher cette page";
    let explication = "Le site n'a pas pu être chargé.";
    if (r.includes("dns") || r.includes("lookup") || r.includes("not known") || r.includes("resolve")) {{
        titre = "Adresse introuvable";
        explication = "Ce site n'existe pas ou l'adresse contient une faute de frappe.";
    }} else if (r.includes("refused")) {{
        titre = "Connexion refusée";
        explication = "Le site existe, mais il refuse la connexion pour le moment.";
    }} else if (r.includes("timed out") || r.includes("timeout")) {{
        titre = "Le site met trop de temps à répondre";
        explication = "Le site est peut-être surchargé ou ta connexion est lente.";
    }} else if (r.includes("sendrequest") || r.includes("connect") || r.includes("network")) {{
        titre = "Pas de connexion au site";
        explication = "Vérifie que le Wi-Fi ou le câble est bien branché, puis réessaie.";
    }}
    const site = location.host || location.href;
    document.title = "Erreur — " + site;
    document.head.innerHTML = '<meta charset="utf-8"><title>' + document.title + '</title><style>{style}</style>';
    document.body.innerHTML = `
      <div class="boite">
        <div class="icone">⚠</div>
        <h1></h1>
        <p class="site"></p>
        <p class="explication"></p>
        <ul>
          <li>Vérifie l'adresse dans la barre en haut.</li>
          <li>Vérifie ta connexion Internet.</li>
          <li>Réessaie dans quelques instants.</li>
        </ul>
        <button onclick="location.reload()">Réessayer</button>
        <button class="discret" onclick="history.back()">Page précédente</button>
        <div class="detail"></div>
      </div>`;
    document.querySelector("h1").textContent = titre;
    document.querySelector(".site").textContent = site;
    document.querySelector(".explication").textContent = explication;
    document.querySelector(".detail").textContent = "Détail technique : " + raison;
}})()"#,
        style = STYLE.replace('\n', " ").replace('\'', "\\'")
    )
}

/// Traduit la page d'erreur de certificat de Servo, sans toucher à ses boutons
/// (le bouton « Autoriser » doit garder son fonctionnement).
pub fn script_erreur_certificat() -> String {
    format!(
        r#"(() => {{
    document.title = "Connexion non sécurisée";
    const style = document.createElement("style");
    style.textContent = '{style} body {{ flex-direction: column; }} body > * {{ max-width: 560px; }}';
    document.head.appendChild(style);
    const raison = document.querySelector("p");
    const titre = document.createElement("h1");
    titre.textContent = "⚠ Connexion non sécurisée";
    const explication = document.createElement("p");
    explication.textContent = "Le certificat de sécurité de ce site n'est pas valide. " +
        "Quelqu'un pourrait essayer d'intercepter ce que tu envoies (mots de passe, cartes bancaires…).";
    document.body.insertBefore(explication, document.body.firstChild);
    document.body.insertBefore(titre, document.body.firstChild);
    if (raison) {{ raison.className = "detail"; }}
    const retour = document.getElementById("leave");
    if (retour) {{ retour.textContent = "Revenir en arrière (conseillé)"; }}
    const autoriser = document.getElementById("allow");
    if (autoriser) {{ autoriser.textContent = "Continuer quand même (temporairement)"; autoriser.className = "discret"; }}
    const octets = document.getElementById("bytes");
    if (octets) {{ octets.className = "detail"; }}
}})()"#,
        style = STYLE.replace('\n', " ").replace('\'', "\\'")
    )
}
