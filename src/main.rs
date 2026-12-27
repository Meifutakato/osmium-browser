/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Osmium Browser — phase 1 : une fenêtre qui affiche des pages web avec Servo.
//!
//! Basé sur l'exemple officiel `components/servo/examples/winit_minimal.rs`
//! du projet Servo, complété avec la souris, le clavier, l'historique
//! et le titre de la fenêtre.
//!
//! Utilisation : `osmium-browser [adresse ou recherche]`

mod accueil;
mod dialog;
mod donnees;
mod erreur;
mod gui;
mod keyutils;
mod langue;
mod pwa;
mod telechargement;
mod video;
mod correctifs;
mod hote;
mod importer;
mod limites;
mod secours;

use crate::langue::{tr, trf};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::error::Error;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use euclid::Scale;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, JSValue, Key, KeyState, Modifiers, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, NamedKey, OffscreenRenderingContext, Opts,
    RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder, WebViewId, WheelDelta,
    WheelEvent, WheelMode, WindowRenderingContext,
};
use tracing::warn;
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Fullscreen, Window, WindowId};

use crate::donnees::Donnees;
use crate::gui::{Commande, Gui};

/// Nom affiché dans la barre de titre.
#[cfg(not(feature = "plus"))]
const NOM_NAVIGATEUR: &str = "Osmium Browser";
#[cfg(feature = "plus")]
const NOM_NAVIGATEUR: &str = "Osmium Browser+";

/// Moteur de recherche utilisé quand le texte saisi n'est pas une adresse.
/// Moteur de recherche choisi dans les paramètres : (adresse, paramètre).
static MOTEUR: std::sync::RwLock<(&str, &str)> =
    std::sync::RwLock::new(("https://duckduckgo.com/", "q"));

fn choisir_moteur(id: &str) {
    if let Ok(mut moteur) = MOTEUR.write() {
        *moteur = donnees::moteur(id);
    }
}

/// En cas de plantage, écrit l'erreur et la pile d'appels dans
/// `~/.local/share/osmium-browser/plantages.log` (à envoyer pour corriger le bug).
fn installer_journal_plantages() {
    let par_defaut = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let pile = std::backtrace::Backtrace::force_capture();
        let date = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let texte = format!(
            "===== Plantage (horodatage {date}, version {}) =====\n{info}\n\n{pile}\n\n",
            env!("CARGO_PKG_VERSION")
        );
        if let Some(dossier) = pwa::dossier_donnees() {
            let _ = std::fs::create_dir_all(&dossier);
            let chemin = dossier.join("plantages.log");
            if let Ok(mut fichier) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&chemin)
            {
                use std::io::Write;
                let _ = fichier.write_all(texte.as_bytes());
                eprintln!("Plantage enregistré dans {}", chemin.display());
            }
        }
        par_defaut(info);
    }));
}

fn main() -> Result<(), Box<dyn Error>> {
    installer_journal_plantages();
    temps("démarrage du programme");
    // Langue de l'interface (Paramètres, sinon celle du système), avant tout texte affiché
    langue::choisir(Donnees::charger().langue.as_deref());
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("Impossible d'installer le fournisseur de cryptographie");

    // Arguments : `osmium-browser [adresse]`
    //          ou `osmium-browser --app <adresse> --app-id <id>` (application web installée)
    let mut arguments = std::env::args().skip(1);
    let mut adresse: Option<String> = None;
    let mut app_id: Option<String> = None;
    let mut mode_app = false;
    let mut force_secours = false;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            // Mode de secours graphique pour ce lancement (raccourci du menu d'applications)
            "--secours" => force_secours = true,
            "--app" => {
                mode_app = true;
                adresse = arguments.next();
            }
            "--app-id" => app_id = arguments.next(),
            _ if adresse.is_none() => adresse = Some(argument),
            _ => {}
        }
    }
    // Sans adresse donnée, on rouvre les onglets de la dernière fois.
    let restaurer = adresse.is_none() && !mode_app;
    let premiere_page = adresse
        .map(|texte| adresse_depuis_saisie(&texte))
        .unwrap_or_else(|| accueil::url());
    let app = mode_app.then(|| app_id.unwrap_or_else(|| "sans-nom".to_string()));
    // Avant toute création de fenêtre ou de fil d'exécution (variables d'environnement de Mesa)
    secours::preparer(force_secours, app.as_deref().unwrap_or("navigateur"));

    let event_loop = EventLoop::with_user_event()
        .build()
        .expect("Impossible de créer la boucle d'événements");
    let mut app = App::Initial {
        waker: Waker::new(&event_loop),
        premiere_page,
        app,
        restaurer,
    };
    let resultat = event_loop.run_app(&mut app);
    temps("boucle terminée, sortie du programme");
    if let Err(erreur) = resultat {
        eprintln!("osmium-browser : {erreur}");
    }
    // Sortie immédiate. Laisser le programme se terminer « normalement » faisait planter le
    // moteur JavaScript de Servo pendant le nettoyage (« pthread_mutex_destroy failed »,
    // erreur de segmentation) : le système enregistrait alors un rapport de plantage de
    // plusieurs centaines de Mo, et la fenêtre restait affichée de longues secondes.
    // Tout ce qui compte (favoris, historique, session) est déjà enregistré à ce stade.
    // L'application n'est pas détruite : c'est justement ce nettoyage qui plante.
    secours::demarrage_reussi();
    std::mem::forget(app);
    unsafe extern "C" {
        fn _exit(code: std::ffi::c_int) -> !;
    }
    unsafe { _exit(0) }
}


/// Ajoute un message à console.log (vidé à chaque démarrage, limité à 5 Mo).
fn journal_console(page: Option<Url>, niveau: &str, message: &str) {
    use std::io::Write;
    use std::sync::Once;
    static VIDER: Once = Once::new();
    let Some(dossier) = pwa::dossier_donnees() else {
        return;
    };
    let chemin = dossier.join("console.log");
    VIDER.call_once(|| {
        let _ = std::fs::write(&chemin, "");
    });
    if std::fs::metadata(&chemin).is_ok_and(|m| m.len() > 5_000_000) {
        return;
    }
    let site = page
        .as_ref()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let message: String = message.chars().take(2000).collect();
    if let Ok(mut fichier) = std::fs::OpenOptions::new().append(true).create(true).open(&chemin) {
        let _ = writeln!(fichier, "[{niveau}] {site} : {message}");
    }
}

/// Mesure du temps de démarrage et de fermeture, écrite dans
/// ~/.local/share/osmium-browser/temps.log (pour trouver ce qui est lent).
fn temps(etape: &str) {
    use std::io::Write;
    use std::sync::OnceLock;
    static DEBUT: OnceLock<std::time::Instant> = OnceLock::new();
    let debut = DEBUT.get_or_init(std::time::Instant::now);
    let Some(dossier) = pwa::dossier_donnees() else {
        return;
    };
    let chemin = dossier.join("temps.log");
    // Le fichier reste petit : on repart de zéro à chaque démarrage.
    let nouveau = etape == "démarrage du programme";
    let fichier = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(!nouveau)
        .truncate(nouveau)
        .open(chemin);
    if let Ok(mut fichier) = fichier {
        let _ = writeln!(fichier, "{:>6} ms  {etape}", debut.elapsed().as_millis());
    }
}

/// Curseur de Servo → curseur d'egui (qui le transmet à la fenêtre).
fn curseur_egui(curseur: servo::Cursor) -> egui::CursorIcon {
    use egui::CursorIcon as E;
    use servo::Cursor as C;
    match curseur {
        C::None => E::None,
        C::Default => E::Default,
        C::Pointer => E::PointingHand,
        C::ContextMenu => E::ContextMenu,
        C::Help => E::Help,
        C::Progress => E::Progress,
        C::Wait => E::Wait,
        C::Cell => E::Cell,
        C::Crosshair => E::Crosshair,
        C::Text => E::Text,
        C::VerticalText => E::VerticalText,
        C::Alias => E::Alias,
        C::Copy => E::Copy,
        C::Move => E::Move,
        C::NoDrop => E::NoDrop,
        C::NotAllowed => E::NotAllowed,
        C::Grab => E::Grab,
        C::Grabbing => E::Grabbing,
        C::EResize => E::ResizeEast,
        C::NResize => E::ResizeNorth,
        C::NeResize => E::ResizeNorthEast,
        C::NwResize => E::ResizeNorthWest,
        C::SResize => E::ResizeSouth,
        C::SeResize => E::ResizeSouthEast,
        C::SwResize => E::ResizeSouthWest,
        C::WResize => E::ResizeWest,
        C::EwResize => E::ResizeHorizontal,
        C::NsResize => E::ResizeVertical,
        C::NeswResize => E::ResizeNeSw,
        C::NwseResize => E::ResizeNwSe,
        C::ColResize => E::ResizeColumn,
        C::RowResize => E::ResizeRow,
        C::AllScroll => E::AllScroll,
        C::ZoomIn => E::ZoomIn,
        C::ZoomOut => E::ZoomOut,
    }
}

/// La fenêtre est réduite (minimisée) ou de taille nulle : rien à dessiner.
fn est_reduite(window: &Window) -> bool {
    let taille = window.inner_size();
    window.is_minimized() == Some(true) || taille.width == 0 || taille.height == 0
}

/// Transforme ce que tape l'utilisateur en adresse :
/// une URL complète, un nom de domaine, ou sinon une recherche.
fn adresse_depuis_saisie(texte: &str) -> Url {
    let texte = texte.trim();
    // Chemin d'un fichier de l'ordinateur : « /home/… », « ~/… » ou « ./… »
    if texte.starts_with('/') || texte.starts_with("~/") || texte.starts_with("./") {
        let chemin = match texte.strip_prefix("~/") {
            Some(reste) => dirs::home_dir().unwrap_or_default().join(reste),
            None => std::path::absolute(texte).unwrap_or_else(|_| texte.into()),
        };
        if chemin.exists() {
            if let Ok(url) = Url::from_file_path(&chemin) {
                return url;
            }
        }
    }
    if let Ok(url) = Url::parse(texte) {
        if url.has_host() || url.scheme() == "file" {
            return url;
        }
    }
    if !texte.contains(' ') && texte.contains('.') {
        if let Ok(url) = Url::parse(&format!("https://{texte}")) {
            return url;
        }
    }
    let (adresse, parametre) = MOTEUR
        .read()
        .map(|m| *m)
        .unwrap_or(("https://duckduckgo.com/", "q"));
    let mut url = Url::parse(adresse).expect("URL de recherche invalide");
    url.query_pairs_mut().clear().append_pair(parametre, texte);
    url
}

struct AppState {
    window: Window,
    servo: Servo,
    /// Contexte de rendu de la fenêtre (là où egui dessine l'interface).
    window_rendering_context: Rc<WindowRenderingContext>,
    /// Image hors écran dans laquelle Servo dessine la page.
    rendering_context: Rc<OffscreenRenderingContext>,
    /// Barre d'outils (egui).
    gui: RefCell<Gui>,
    /// Les onglets, dans l'ordre d'affichage.
    webviews: RefCell<Vec<WebView>>,
    /// Index de l'onglet affiché.
    actif: Cell<usize>,
    /// Le dernier onglet a été fermé : quitter le navigateur.
    quitter: Cell<bool>,
    /// Favoris et historique.
    donnees: RefCell<Donnees>,
    /// Fenêtre d'application web installée (pas d'onglets, pas d'historique).
    mode_app: bool,
    /// Manifeste d'application web trouvé dans chaque onglet.
    manifestes: Rc<RefCell<HashMap<WebViewId, Url>>>,
    /// Fenêtres ouvertes par les pages (menu clic droit, <select>, alert…), par onglet.
    dialogues: RefCell<HashMap<WebViewId, Vec<dialog::Dialog>>>,
    /// Messages envoyés par les tâches de fond (installation…), à afficher.
    messages: Arc<Mutex<Vec<String>>>,
    waker: Waker,
    /// Dernière position connue de la souris dans la fenêtre (pixels physiques).
    position_souris: Cell<DevicePoint>,
    /// Servo a une nouvelle image de la page (ou l'onglet a changé) : à redessiner.
    page_a_peindre: Cell<bool>,
    /// Une page (vidéo…) est en plein écran.
    plein_ecran_page: Cell<bool>,
    /// Dernière vidéo envoyée au lecteur Osmium (évite de la lancer deux fois).
    derniere_video: RefCell<Option<(String, std::time::Instant)>>,
    /// Lien faible vers soi-même, pour les réponses de la page qui arrivent plus tard.
    moi: RefCell<std::rc::Weak<AppState>>,
    /// Onglets rouverts au démarrage mais pas encore chargés : chargés au premier clic.
    /// (Charger tous les onglets d'un coup ralentissait le démarrage et prenait de la RAM.)
    differes: RefCell<HashMap<WebViewId, Url>>,
    /// Touches de modification enfoncées (Ctrl, Alt, Maj, Super).
    modificateurs: Cell<ModifiersState>,
}

impl AppState {
    fn webview_active(&self) -> Option<WebView> {
        self.webviews.borrow().get(self.actif.get()).cloned()
    }

    fn est_actif(&self, webview: &WebView) -> bool {
        self.webview_active()
            .is_some_and(|actif| actif.id() == webview.id())
    }

    /// Hauteur des barres (onglets + outils) en pixels physiques.
    fn hauteur_barre_px(&self) -> f32 {
        self.gui.borrow().hauteur_barre() * self.window.scale_factor() as f32
    }

    /// Position de la souris relative à la page (sous la barre d'outils),
    /// ou `None` si la souris est sur la barre d'outils.
    fn point_dans_page(&self) -> Option<DevicePoint> {
        let p = self.position_souris.get();
        let hauteur = self.hauteur_barre_px();
        // Sous les barres, et pas sur une fenêtre de l'interface (historique…).
        (p.y >= hauteur && !self.gui.borrow().pointeur_sur_interface())
            .then(|| DevicePoint::new(p.x, p.y - hauteur))
    }

    /// Onglet restauré sans charger la page : une page vide titrée avec le nom du site.
    fn nouvel_onglet_differe(self: &Rc<Self>, url: Url) {
        let nom = url.host_str().unwrap_or("-").trim_start_matches("www.").to_string();
        let attente = Url::parse(&format!(
            "data:text/html;charset=utf-8,<title>{}</title><body style=\"background:%230d1233\">",
            nom.replace(['<', '>', '&', '#', '%'], "")
        ))
        .unwrap_or_else(|_| accueil::url());
        self.nouvel_onglet(attente);
        if let Some(webview) = self.webviews.borrow().last() {
            self.differes.borrow_mut().insert(webview.id(), url);
        }
    }

    /// Si `url` est une vidéo YouTube et que le lecteur Osmium est activé, la lance dans mpv.
    fn lire_video_si_besoin(&self, url: &Url) -> bool {
        let actif = self
            .donnees
            .try_borrow()
            .map(|d| d.lecteur_video)
            .unwrap_or(true);
        if !actif || !video::est_une_video(url) {
            return false;
        }
        // La même vidéo peut arriver par deux chemins (clic, puis changement d'adresse) :
        // on ne la lance qu'une fois.
        let mut sans_marqueur = url.clone();
        sans_marqueur.set_fragment(None);
        let cle = sans_marqueur.to_string();
        {
            let mut derniere = self.derniere_video.borrow_mut();
            if derniere
                .as_ref()
                .is_some_and(|(u, quand)| *u == cle && quand.elapsed().as_secs() < 5)
            {
                return true;
            }
            *derniere = Some((cle, std::time::Instant::now()));
        }
        let message = video::lire(url);
        if let Ok(mut messages) = self.messages.lock() {
            messages.push(message);
        }
        self.window.request_redraw();
        true
    }

    /// Ajoute un onglet déjà créé et l'affiche.
    fn ajouter_onglet(&self, webview: WebView) {
        let index = {
            let mut webviews = self.webviews.borrow_mut();
            webviews.push(webview);
            webviews.len() - 1
        };
        self.activer(index);
    }

    /// Ouvre un nouvel onglet sur une adresse.
    fn nouvel_onglet(self: &Rc<Self>, url: Url) {
        // Vidéo YouTube : lue par le lecteur Osmium. S'il n'y a encore aucun onglet
        // (lien ouvert depuis une autre appli), on ouvre aussi la page « Nouvel onglet ».
        let url = if self.lire_video_si_besoin(&url) {
            if !self.webviews.borrow().is_empty() {
                return;
            }
            accueil::url()
        } else {
            url
        };
        let webview = WebViewBuilder::new(&self.servo, self.rendering_context.clone())
            .url(url)
            .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
            .delegate(self.clone())
            .build();
        self.ajouter_onglet(webview);
    }

    /// Affiche l'onglet numéro `index` et cache les autres.
    fn activer(&self, index: usize) {
        let webviews = self.webviews.borrow();
        let Some(cible) = webviews.get(index) else {
            return;
        };
        self.actif.set(index);
        self.page_a_peindre.set(true);
        // Onglet restauré pas encore chargé : on le charge maintenant.
        if let Some(url) = self.differes.borrow_mut().remove(&cible.id()) {
            cible.load(url);
        }
        for webview in webviews.iter() {
            if webview.id() == cible.id() {
                webview.show();
                webview.set_focused(self.gui.borrow().page_a_le_focus);
            } else {
                webview.set_focused(false);
                webview.hide();
            }
        }
        self.mettre_a_jour_titre(cible.page_title());
        {
            let mut gui = self.gui.borrow_mut();
            gui.onglet_change();
            gui.curseur_page = egui::CursorIcon::Default;
        }
        self.window.request_redraw();
    }

    /// Enregistre les onglets ouverts, pour les rouvrir au prochain démarrage.
    fn sauver_session(&self) {
        if self.mode_app {
            return;
        }
        let urls: Vec<String> = self
            .webviews
            .borrow()
            .iter()
            .filter_map(|w| {
                let differe = self.differes.borrow().get(&w.id()).cloned();
                differe.or_else(|| w.url()).map(donnees::sans_identifiants)
            })
            .filter(|u| matches!(u.scheme(), "http" | "https" | "file"))
            .map(|u| u.to_string())
            .collect();
        if let Ok(mut donnees) = self.donnees.try_borrow_mut() {
            if donnees.session != urls || donnees.session_onglet_actif != self.actif.get() {
                donnees.session = urls;
                donnees.session_onglet_actif = self.actif.get();
                donnees.sauvegarder();
            }
        }
    }

    /// Ferme l'onglet numéro `index`. Fermer le dernier onglet quitte le navigateur.
    fn fermer(&self, index: usize) {
        let restants = {
            let mut webviews = self.webviews.borrow_mut();
            if index >= webviews.len() {
                return;
            }
            let ferme = webviews.remove(index);
            self.dialogues.borrow_mut().remove(&ferme.id());
            webviews.len()
        };
        self.sauver_session();
        if restants == 0 {
            self.quitter.set(true);
            self.window.request_redraw();
            return;
        }
        let actif = self.actif.get();
        let nouvel_actif = if index < actif || actif >= restants {
            actif.saturating_sub(1)
        } else {
            actif
        };
        self.activer(nouvel_actif.min(restants - 1));
    }

    fn executer(self: &Rc<Self>, commande: Commande) {
        let nombre = self.webviews.borrow().len();
        match commande {
            Commande::NouvelOnglet => {
                self.nouvel_onglet(accueil::url());
                self.gui.borrow_mut().demander_focus_adresse();
                return;
            }
            Commande::Activer(index) => {
                self.activer(index);
                return;
            }
            Commande::Fermer(index) => {
                self.fermer(index);
                return;
            }
            Commande::FermerActif => {
                self.fermer(self.actif.get());
                return;
            }
            Commande::OngletSuivant if nombre > 0 => {
                self.activer((self.actif.get() + 1) % nombre);
                return;
            }
            Commande::OngletPrecedent if nombre > 0 => {
                self.activer((self.actif.get() + nombre - 1) % nombre);
                return;
            }
            Commande::BasculerHistorique => {
                self.gui.borrow_mut().basculer_historique();
                self.window.request_redraw();
                return;
            }
            Commande::EffacerHistorique => {
                let mut donnees = self.donnees.borrow_mut();
                donnees.effacer_historique();
                donnees.sauvegarder();
                self.window.request_redraw();
                return;
            }
            Commande::SupprimerFavori(url) => {
                let mut donnees = self.donnees.borrow_mut();
                donnees.supprimer_favori(&url);
                donnees.sauvegarder();
                accueil::generer(&donnees);
                self.window.request_redraw();
                return;
            }
            Commande::BasculerParametres => {
                self.gui.borrow_mut().basculer_parametres();
                self.window.request_redraw();
                return;
            }
            Commande::ChangerMoteur(id) => {
                choisir_moteur(&id);
                let mut donnees = self.donnees.borrow_mut();
                donnees.moteur = id;
                donnees.sauvegarder();
                accueil::generer(&donnees);
                self.window.request_redraw();
                return;
            }
            Commande::ChangerLangue(code) => {
                langue::choisir(code.as_deref());
                let mut donnees = self.donnees.borrow_mut();
                donnees.langue = code;
                donnees.sauvegarder();
                accueil::generer(&donnees);
                drop(donnees);
                self.gui.borrow().appliquer_police();
                self.window.request_redraw();
                return;
            }
            Commande::ChangerLecteurVideo(oui) => {
                let mut donnees = self.donnees.borrow_mut();
                donnees.lecteur_video = oui;
                donnees.sauvegarder();
                self.window.request_redraw();
                return;
            }
            Commande::ChangerRestauration(oui) => {
                let mut donnees = self.donnees.borrow_mut();
                donnees.restaurer_onglets = oui;
                donnees.sauvegarder();
                self.window.request_redraw();
                return;
            }
            Commande::BasculerApplications => {
                let mut gui = self.gui.borrow_mut();
                if gui.basculer_applications() {
                    gui.applications = pwa::lister();
                }
                drop(gui);
                self.window.request_redraw();
                return;
            }
            Commande::OuvrirApplication(app) => {
                pwa::ouvrir(&app);
                return;
            }
            Commande::DesinstallerApplication(id) => {
                let message = match pwa::desinstaller(&id) {
                    Ok(()) => tr("Application désinstallée."),
                    Err(erreur) => trf("Désinstallation impossible : {erreur}", &[("erreur", &erreur.to_string())]),
                };
                let mut gui = self.gui.borrow_mut();
                gui.applications = pwa::lister();
                gui.afficher_message(message);
                drop(gui);
                self.window.request_redraw();
                return;
            }
            Commande::InstallerPwa => {
                self.installer_pwa();
                return;
            }
            Commande::OuvrirDansNouvelOnglet(texte) => {
                self.nouvel_onglet(adresse_depuis_saisie(&texte));
                return;
            }
            Commande::OuvrirTelechargements => {
                telechargement::ouvrir_dossier();
                return;
            }
            Commande::FocusAdresse => {
                self.gui.borrow_mut().demander_focus_adresse();
                self.window.request_redraw();
                return;
            }
            Commande::ImporterFavoris(i, source) => {
                let resultat = match importer::lire(&source) {
                    Ok(favoris) => {
                        let mut donnees = self.donnees.borrow_mut();
                        let n = donnees.ajouter_favoris(favoris);
                        donnees.sauvegarder();
                        accueil::generer(&donnees);
                        trf("✔ {n} favoris ajoutés", &[("n", &n.to_string())])
                    }
                    Err(erreur) => trf("Import impossible : {erreur}", &[("erreur", &erreur)]),
                };
                if let Some(b) = self.gui.borrow_mut().bienvenue.as_mut() {
                    b.resultat_import(i, resultat);
                }
                self.window.request_redraw();
                return;
            }
            Commande::DefinirParDefaut => {
                let ok = definir_par_defaut();
                if let Some(b) = self.gui.borrow_mut().bienvenue.as_mut() {
                    b.par_defaut = ok && gui::est_navigateur_par_defaut();
                    b.message_defaut = (!b.par_defaut).then(|| {
                        tr("Le système n'a pas accepté : choisis Osmium Browser dans ses réglages d'applications par défaut.")
                    });
                }
                self.window.request_redraw();
                return;
            }
            Commande::TerminerBienvenue => {
                self.gui.borrow_mut().bienvenue = None;
                let mut donnees = self.donnees.borrow_mut();
                donnees.accueil_fait = true;
                donnees.sauvegarder();
                self.window.request_redraw();
                return;
            }
            Commande::ChangerSecours(oui) => {
                secours::enregistrer(oui);
                self.window.request_redraw();
                return;
            }
            Commande::OuvrirLimites => {
                if let Some(url) = limites::generer() {
                    self.nouvel_onglet(url);
                }
                self.gui.borrow_mut().basculer_parametres();
                self.window.request_redraw();
                return;
            }
            Commande::RevoirBienvenue => {
                let mut gui = self.gui.borrow_mut();
                gui.basculer_parametres();
                gui.bienvenue = Some(gui::Bienvenue::nouveau());
                drop(gui);
                self.window.request_redraw();
                return;
            }
            _ => {}
        }

        let Some(webview) = self.webview_active() else {
            return;
        };
        match commande {
            Commande::OuvrirRecherche => {
                if !self.mode_app {
                    let mut gui = self.gui.borrow_mut();
                    gui.recherche.get_or_insert_with(Default::default).focus = true;
                    gui.page_a_le_focus = false;
                    drop(gui);
                    webview.set_focused(false);
                    self.window.request_redraw();
                }
                return;
            }
            Commande::Chercher { texte, arriere } => {
                let faible = Rc::downgrade(self);
                webview.evaluate_javascript(script_recherche(&texte, arriere), move |resultat| {
                    let Some(etat) = faible.upgrade() else {
                        return;
                    };
                    if let (Ok(JSValue::String(r)), Ok(mut gui)) = (resultat, etat.gui.try_borrow_mut()) {
                        if let Some(recherche) = gui.recherche.as_mut() {
                            recherche.resultat = r;
                        }
                    }
                    etat.window.request_redraw();
                });
                return;
            }
            Commande::FermerRecherche => {
                self.gui.borrow_mut().recherche = None;
                webview.evaluate_javascript(SCRIPT_FIN_RECHERCHE, |_| {});
                self.gui.borrow_mut().page_a_le_focus = true;
                self.window.request_redraw();
            }
            Commande::BasculerPleinEcran => {
                let plein = self.gui.borrow().plein_ecran;
                if plein {
                    if self.plein_ecran_page.get() {
                        webview.exit_fullscreen();
                    }
                    self.plein_ecran_page.set(false);
                    self.window.set_fullscreen(None);
                } else {
                    self.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                }
                self.gui.borrow_mut().plein_ecran = !plein;
                self.window.request_redraw();
            }
            Commande::Precedent => {
                webview.go_back(1);
            }
            Commande::Suivant => {
                webview.go_forward(1);
            }
            Commande::Recharger => webview.reload(),
            Commande::Accueil => webview.load(accueil::url()),
            Commande::Aller(texte) => {
                if !texte.trim().is_empty() {
                    let url = adresse_depuis_saisie(&texte);
                    if self.lire_video_si_besoin(&url) {
                    } else if telechargement::est_un_fichier(&url) {
                        self.lancer_telechargement(url, webview.url());
                    } else {
                        webview.load(url);
                    }
                }
            }
            Commande::ZoomPlus | Commande::ZoomMoins | Commande::ZoomNormal => {
                const NIVEAUX: [f32; 13] = [
                    0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
                ];
                let actuel = webview.page_zoom();
                let nouveau = match commande {
                    Commande::ZoomPlus => NIVEAUX
                        .iter()
                        .copied()
                        .find(|n| *n > actuel + 0.01)
                        .unwrap_or(3.0),
                    Commande::ZoomMoins => NIVEAUX
                        .iter()
                        .rev()
                        .copied()
                        .find(|n| *n < actuel - 0.01)
                        .unwrap_or(0.3),
                    _ => 1.0,
                };
                webview.set_page_zoom(nouveau);
                self.gui
                    .borrow_mut()
                    .afficher_message(trf("Zoom : {pourcent} %", &[("pourcent", &(nouveau * 100.0).round().to_string())]));
                self.window.request_redraw();
                return;
            }
            Commande::BasculerFavori => {
                if let Some(url) = webview.url().map(donnees::sans_identifiants) {
                    let mut donnees = self.donnees.borrow_mut();
                    donnees.basculer_favori(&url, webview.page_title());
                    donnees.sauvegarder();
                    accueil::generer(&donnees);
                }
                self.window.request_redraw();
            }
            _ => return,
        }
        webview.set_focused(true);
    }

    /// Télécharge un fichier dans un thread, avec un message au début et à la fin.
    fn lancer_telechargement(&self, url: Url, page: Option<Url>) {
        if let Ok(mut gui) = self.gui.try_borrow_mut() {
            gui.afficher_message(tr("Téléchargement en cours… (Ctrl+J : dossier Téléchargements)"));
        }
        self.window.request_redraw();
        let messages = self.messages.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let message = match telechargement::telecharger(&url, page.as_ref()) {
                Ok(chemin) => {
                    let nom = chemin
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let _ = hote::commande("notify-send")
                        .args(["-a", "Osmium Browser", "-i", "osmium-browser"])
                        .arg(tr("Téléchargement terminé"))
                        .arg(&nom)
                        .spawn();
                    trf("Téléchargé : « {nom} » (dossier Téléchargements, Ctrl+J)", &[("nom", &nom)])
                }
                Err(erreur) => trf("Téléchargement impossible : {erreur}", &[("erreur", &erreur.to_string())]),
            };
            if let Ok(mut messages) = messages.lock() {
                messages.push(message);
            }
            waker.wake();
        });
    }

    /// Installe l'application web de l'onglet actif (dans un thread : réseau + disque).
    fn installer_pwa(&self) {
        let Some(webview) = self.webview_active() else {
            return;
        };
        let (Some(page), Some(manifeste)) = (
            webview.url(),
            self.manifestes.borrow().get(&webview.id()).cloned(),
        ) else {
            return;
        };
        self.gui
            .borrow_mut()
            .afficher_message(tr("Installation de l'application…"));
        self.window.request_redraw();
        let messages = self.messages.clone();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let message = match pwa::installer(&manifeste, &page) {
                Ok(nom) => {
                    trf("« {nom} » est installée : elle est dans le menu des applications.", &[("nom", &nom)])
                }
                Err(erreur) => trf("Installation impossible : {erreur}", &[("erreur", &erreur.to_string())]),
            };
            if let Ok(mut messages) = messages.lock() {
                messages.push(message);
            }
            waker.wake();
        });
    }

    fn mettre_a_jour_titre(&self, titre: Option<String>) {
        if self.mode_app {
            // Application web : juste le titre de la page, comme une vraie application.
            self.window.set_title(titre.as_deref().unwrap_or("").trim());
            return;
        }
        let titre = match titre {
            Some(t) if !t.trim().is_empty() => format!("{} — {NOM_NAVIGATEUR}", t.trim()),
            _ => NOM_NAVIGATEUR.to_string(),
        };
        self.window.set_title(&titre);
    }

    /// Raccourcis clavier du navigateur. Renvoie la commande si la touche en est une.
    fn raccourci(&self, evenement: &servo::KeyboardEvent) -> Option<Commande> {
        let ev = &evenement.event;
        if ev.state != KeyState::Down {
            return None;
        }
        let alt = ev.modifiers.contains(Modifiers::ALT);
        let ctrl = ev.modifiers.contains(Modifiers::CONTROL);
        let maj = ev.modifiers.contains(Modifiers::SHIFT);
        let lettre = |l: &str| matches!(&ev.key, Key::Character(c) if c.eq_ignore_ascii_case(l));
        Some(match &ev.key {
            // Alt + ← / Alt + → : historique
            Key::Named(NamedKey::ArrowLeft) if alt => Commande::Precedent,
            Key::Named(NamedKey::ArrowRight) if alt => Commande::Suivant,
            // F5 ou Ctrl + R : recharger
            Key::Named(NamedKey::F5) => Commande::Recharger,
            _ if ctrl && lettre("r") => Commande::Recharger,
            // Ctrl + L : barre d'adresse
            _ if ctrl && lettre("l") => Commande::FocusAdresse,
            // Ctrl + T : nouvel onglet, Ctrl + W : fermer l'onglet
            _ if ctrl && lettre("t") => Commande::NouvelOnglet,
            _ if ctrl && lettre("w") => Commande::FermerActif,
            // Ctrl + Tab / Ctrl + Maj + Tab : onglet suivant / précédent
            Key::Named(NamedKey::Tab) if ctrl && maj => Commande::OngletPrecedent,
            Key::Named(NamedKey::Tab) if ctrl => Commande::OngletSuivant,
            // Alt + Début : page d'accueil
            Key::Named(NamedKey::Home) if alt => Commande::Accueil,
            // Ctrl + D : favori, Ctrl + H : historique
            _ if ctrl && lettre("d") => Commande::BasculerFavori,
            _ if ctrl && lettre("h") => Commande::BasculerHistorique,
            // Ctrl + / Ctrl − / Ctrl 0 : zoom (aussi sur le pavé numérique)
            Key::Character(c) if ctrl && (c == "+" || c == "=") => Commande::ZoomPlus,
            Key::Character(c) if ctrl && c == "-" => Commande::ZoomMoins,
            Key::Character(c) if ctrl && (c == "0" || c == "à") => Commande::ZoomNormal,
            // Ctrl + F : rechercher dans la page, Ctrl + J : téléchargements
            _ if ctrl && lettre("f") => Commande::OuvrirRecherche,
            _ if ctrl && lettre("j") => Commande::OuvrirTelechargements,
            // F11 : plein écran ; Échap en sort
            Key::Named(NamedKey::F11) => Commande::BasculerPleinEcran,
            Key::Named(NamedKey::Escape)
                if self.gui.try_borrow().is_ok_and(|g| g.plein_ecran) =>
            {
                Commande::BasculerPleinEcran
            }
            _ => return None,
        })
    }
}

impl servo::WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.page_a_peindre.set(true);
        self.window.request_redraw();
    }

    fn notify_page_title_changed(&self, webview: WebView, titre: Option<String>) {
        // try_borrow_mut : si l'interface est en train de lire les données, on n'insiste pas.
        if let (Some(url), Some(t), Ok(mut donnees)) = (
            webview.url(),
            titre.as_deref(),
            self.donnees.try_borrow_mut(),
        ) {
            if donnees.mettre_a_jour_titre(&url, t) {
                donnees.sauvegarder();
            }
        }
        if self.est_actif(&webview) {
            self.mettre_a_jour_titre(titre);
        }
        // Le titre de l'onglet change aussi.
        self.window.request_redraw();
    }

    /// Nouvelle icône de site : enregistrée sur le disque, affichée dans l'onglet,
    /// les favoris et la page « Nouvel onglet ».
    /// La page demande une fenêtre : menu clic droit, liste <select>, alert, fichier…
    fn show_embedder_control(&self, webview: WebView, controle: servo::EmbedderControl) {
        use servo::EmbedderControl as C;
        let dialogue = match controle {
            C::SelectElement(liste) => dialog::Dialog::new_select_element_dialog(liste),
            C::ColorPicker(couleur) => dialog::Dialog::new_color_picker_dialog(couleur),
            C::FilePicker(fichier) => {
                dialog::Dialog::new_file_dialog(fichier, &self.window, self.waker.clone())
            }
            C::SimpleDialog(simple) => dialog::Dialog::new_simple_dialog(simple),
            C::ContextMenu(menu) => dialog::Dialog::new_context_menu(menu),
            // Saisie de texte (IME) et infobulles : pas encore gérées.
            _ => return,
        };
        self.dialogues
            .borrow_mut()
            .entry(webview.id())
            .or_default()
            .push(dialogue);
        self.window.request_redraw();
    }

    fn hide_embedder_control(&self, webview: WebView, id: servo::EmbedderControlId) {
        if let Some(liste) = self.dialogues.borrow_mut().get_mut(&webview.id()) {
            liste.retain(|d| d.embedder_control_id() != Some(id));
        }
        self.window.request_redraw();
    }

    /// Un site demande une autorisation (notifications, micro…).
    fn request_permission(&self, webview: WebView, demande: servo::PermissionRequest) {
        self.dialogues
            .borrow_mut()
            .entry(webview.id())
            .or_default()
            .push(dialog::Dialog::new_permission_request_dialog(demande));
        self.window.request_redraw();
    }

    /// Un site demande un identifiant et un mot de passe (authentification HTTP).
    fn request_authentication(&self, webview: WebView, demande: servo::AuthenticationRequest) {
        self.dialogues
            .borrow_mut()
            .entry(webview.id())
            .or_default()
            .push(dialog::Dialog::new_authentication_dialog(demande));
        self.window.request_redraw();
    }

    /// La page change le curseur (main sur un lien, barre de texte…).
    fn notify_cursor_changed(&self, webview: WebView, curseur: servo::Cursor) {
        if !self.est_actif(&webview) {
            return;
        }
        if let Ok(mut gui) = self.gui.try_borrow_mut() {
            gui.curseur_page = curseur_egui(curseur);
        }
        self.window.request_redraw();
    }

    fn notify_favicon_changed(&self, webview: WebView) {
        let Some(hote) = webview.url().and_then(|u| u.host_str().map(str::to_string)) else {
            return;
        };
        if let Some(image) = webview.favicon() {
            accueil::enregistrer_favicon(&hote, &image);
        }
        if let Ok(mut gui) = self.gui.try_borrow_mut() {
            gui.oublier_favicon(&hote);
        }
        if let Ok(donnees) = self.donnees.try_borrow() {
            let est_favori = donnees
                .favoris
                .iter()
                .any(|f| Url::parse(&f.url).is_ok_and(|u| u.host_str() == Some(hote.as_str())));
            if est_favori {
                accueil::generer(&donnees);
            }
        }
        self.window.request_redraw();
    }

    /// Page chargée : on l'ajoute à l'historique.
    fn notify_load_status_changed(&self, webview: WebView, statut: servo::LoadStatus) {
        if statut == servo::LoadStatus::Started {
            self.manifestes.borrow_mut().remove(&webview.id());
        }
        // Pages d'erreur de Servo (en anglais) : remplacées par la version Osmium.
        if statut == servo::LoadStatus::Complete {
            static PREMIERE_PAGE: std::sync::Once = std::sync::Once::new();
            PREMIERE_PAGE.call_once(|| temps("première page chargée"));
            let script = match webview.page_title().as_deref() {
                Some(erreur::TITRE_ERREUR_RESEAU) => Some(erreur::script_erreur_reseau()),
                Some(erreur::TITRE_ERREUR_CERTIFICAT) => Some(erreur::script_erreur_certificat()),
                _ => None,
            };
            if let Some(script) = script {
                webview.evaluate_javascript(script, |_| {});
                return;
            }
            webview.evaluate_javascript(telechargement::SCRIPT_LIENS, |_| {});
            // Servo affiche « Unknown content type » pour un fichier qu'il ne sait pas
            // montrer (lien sans extension, redirection…) : on le télécharge à sa place.
            let faible = self.moi.borrow().clone();
            let page = webview.clone();
            webview.evaluate_javascript(telechargement::SCRIPT_TYPE_INCONNU, move |resultat| {
                if !matches!(resultat, Ok(JSValue::Boolean(true))) {
                    return;
                }
                let (Some(etat), Some(url)) = (faible.upgrade(), page.url()) else {
                    return;
                };
                etat.lancer_telechargement(url, None);
                if page.can_go_back() {
                    page.go_back(1);
                } else {
                    page.load(accueil::url());
                }
            });
            if webview.url().is_some_and(|u| video::est_youtube(&u)) {
                webview.evaluate_javascript(correctifs::SCRIPT_YOUTUBE, |_| {});
            }
            let lecteur = self.donnees.try_borrow().map(|d| d.lecteur_video).unwrap_or(true);
            if lecteur && webview.url().is_some_and(|u| video::est_youtube(&u)) {
                webview.evaluate_javascript(video::SCRIPT_YOUTUBE, |_| {});
            }
            // Mode diagnostic (OSMIUM_DIAG=1) : détaille les erreurs JavaScript de la page
            // (pile d'appels + extrait du code fautif) dans console.log.
            if std::env::var_os("OSMIUM_DIAG").is_some() {
                webview.evaluate_javascript(SCRIPT_DIAGNOSTIC, |_| {});
            }
            // Nouvelle page : l'ancienne recherche ne vaut plus.
            if self.est_actif(&webview) {
                if let Ok(mut gui) = self.gui.try_borrow_mut() {
                    if let Some(recherche) = gui.recherche.as_mut() {
                        recherche.resultat.clear();
                    }
                }
            }
        }
        if statut == servo::LoadStatus::Complete && !self.mode_app {
            // Cherche un manifeste d'application web dans la page.
            let manifestes = self.manifestes.clone();
            let id = webview.id();
            webview.evaluate_javascript(pwa::SCRIPT_MANIFESTE, move |resultat| {
                let url = match resultat {
                    Ok(JSValue::String(href)) => Url::parse(&href).ok(),
                    _ => None,
                };
                let mut manifestes = manifestes.borrow_mut();
                match url {
                    Some(url) => {
                        manifestes.insert(id, url);
                    }
                    None => {
                        manifestes.remove(&id);
                    }
                }
            });
        }
        if statut == servo::LoadStatus::Complete && !self.mode_app {
            if let (Some(url), Ok(mut donnees)) = (webview.url().map(donnees::sans_identifiants), self.donnees.try_borrow_mut()) {
                if donnees.ajouter_visite(&url, webview.page_title()) {
                    donnees.sauvegarder();
                }
            }
            self.sauver_session();
        }
        self.window.request_redraw();
    }

    /// Un lien vers un fichier (.zip, .pdf…) : Servo ne sait pas le télécharger, on le fait nous-mêmes.
    fn request_navigation(&self, webview: WebView, requete: servo::NavigationRequest) {
        if self.lire_video_si_besoin(&requete.url) {
            requete.deny();
            return;
        }
        if !telechargement::est_un_fichier(&requete.url) {
            requete.allow();
            return;
        }
        let url = requete.url.clone();
        requete.deny();
        self.lancer_telechargement(url, webview.url());
    }

    /// Messages de la console JavaScript des pages (erreurs comprises), écrits dans
    /// ~/.local/share/osmium-browser/console.log : sert à trouver pourquoi un site ne marche pas.
    fn show_console_message(&self, webview: WebView, niveau: servo::ConsoleLogLevel, message: String) {
        journal_console(webview.url().map(donnees::sans_identifiants), &format!("{niveau:?}"), &message);
    }

    /// L'adresse d'un onglet a changé. Attrape les vidéos YouTube arrivées autrement que par
    /// un clic (nouvel onglet, redirection, YouTube qui change de page tout seul…).
    fn notify_url_changed(&self, webview: WebView, url: Url) {
        if !self.lire_video_si_besoin(&url) {
            return;
        }
        // La page de la vidéo ne peut pas être lue ici : on revient en arrière,
        // ou on ferme l'onglet ouvert juste pour elle.
        if webview.can_go_back() {
            webview.go_back(1);
            return;
        }
        let index = self
            .webviews
            .borrow()
            .iter()
            .position(|w| w.id() == webview.id());
        match index {
            Some(index) if self.webviews.borrow().len() > 1 => self.fermer(index),
            _ => {
                webview.load(accueil::url());
            }
        }
    }

    /// Une vidéo (ou une page) passe en plein écran ou en sort.
    fn notify_fullscreen_state_changed(&self, _webview: WebView, plein: bool) {
        self.plein_ecran_page.set(plein);
        self.window
            .set_fullscreen(plein.then_some(Fullscreen::Borderless(None)));
        if let Ok(mut gui) = self.gui.try_borrow_mut() {
            gui.plein_ecran = plein;
        }
        self.window.request_redraw();
    }

    /// Un lien `target="_blank"` ou `window.open()` : ouvrir un nouvel onglet.
    fn request_create_new(&self, parent: WebView, requete: servo::CreateNewWebViewRequest) {
        let webview = requete
            .builder(self.rendering_context.clone())
            .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
            .delegate(parent.delegate())
            .build();
        self.ajouter_onglet(webview);
    }

    /// La page s'est fermée elle-même (`window.close()`).
    fn notify_closed(&self, webview: WebView) {
        let index = self
            .webviews
            .borrow()
            .iter()
            .position(|w| w.id() == webview.id());
        if let Some(index) = index {
            self.fermer(index);
        }
    }
}

enum App {
    Initial {
        waker: Waker,
        premiere_page: Url,
        /// `Some(id)` : fenêtre d'application web installée.
        app: Option<String>,
        /// Rouvrir les onglets de la session précédente.
        restaurer: bool,
    },
    Running(Rc<AppState>),
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Self::Initial {
            waker,
            premiere_page,
            app,
            restaurer,
        } = self
        else {
            return;
        };

        let display_handle = event_loop
            .display_handle()
            .expect("Impossible d'obtenir l'affichage");
        // Fenêtre maximisée : elle s'adapte à la taille de l'écran.
        let mut attributs = Window::default_attributes()
            .with_title(NOM_NAVIGATEUR)
            .with_inner_size(LogicalSize::new(1280.0, 800.0))
            .with_maximized(app.is_none());
        // Nom de fenêtre propre à chaque application web : le système l'associe
        // à son raccourci (StartupWMClass) et l'affiche avec sa propre icône.
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland;
            use winit::platform::x11::WindowAttributesExtX11;
            let classe = match app {
                Some(id) => format!("osmium-pwa-{id}"),
                // Flatpak : le raccourci du menu porte l'identifiant Flatpak
                None => hote::flatpak().unwrap_or_else(|| "osmium-browser".to_string()),
            };
            attributs = WindowAttributesExtWayland::with_name(attributs, &classe, &classe);
            attributs = WindowAttributesExtX11::with_name(attributs, &classe, &classe);
        }
        let window = event_loop
            .create_window(attributs)
            .expect("Impossible de créer la fenêtre");
        let window_handle = window
            .window_handle()
            .expect("Impossible d'obtenir la fenêtre");

        let window_rendering_context = Rc::new(
            WindowRenderingContext::new(display_handle, window_handle, window.inner_size())
                .expect("Impossible de créer le contexte de rendu"),
        );
        window_rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");
        let rendering_context =
            Rc::new(window_rendering_context.offscreen_context(window.inner_size()));

        let gui = Gui::new(
            event_loop,
            rendering_context.clone(),
            premiere_page.as_str(),
            app.is_some(),
        );

        // Profil (cookies, stockage) : un pour le navigateur, un par application web.
        let profil = match app {
            Some(id) => pwa::dossier_app(id).map(|d| d.join("profil")),
            None => pwa::dossier_donnees().map(|d| d.join("profil")),
        };
        if let Some(profil) = &profil {
            let _ = std::fs::create_dir_all(profil);
        }
        temps("fenêtre et rendu prêts");
        let donnees = Donnees::charger();
        let servo = ServoBuilder::default()
            .opts(Opts {
                config_dir: profil,
                ..Default::default()
            })
            .preferences(servo::Preferences {
                // IntersectionObserver : désactivé par défaut dans Servo, mais indispensable à
                // YouTube (les résultats de recherche restaient vides : « throw new TypeError("li") »
                // quand window.IntersectionObserver n'existe pas) et à beaucoup de sites
                // (chargement des images et listes au fil du défilement).
                dom_intersection_observer_enabled: true,
                // Langue demandée aux sites : celle choisie dans les Paramètres (sinon celle du système)
                intl_locale_override: donnees
                    .langue
                    .as_deref()
                    .map(langue::pour_les_sites)
                    .unwrap_or_default(),
                ..Default::default()
            })
            .event_loop_waker(Box::new(waker.clone()))
            .build();
        servo.setup_logging();
        temps("moteur Servo prêt");

        let app_state = Rc::new(AppState {
            window,
            servo,
            window_rendering_context,
            rendering_context,
            gui: RefCell::new(gui),
            webviews: Default::default(),
            actif: Cell::new(0),
            quitter: Cell::new(false),
            donnees: RefCell::new(donnees),
            mode_app: app.is_some(),
            manifestes: Default::default(),
            dialogues: Default::default(),
            messages: Default::default(),
            waker: waker.clone(),
            position_souris: Cell::new(DevicePoint::zero()),
            page_a_peindre: Cell::new(true),
            plein_ecran_page: Cell::new(false),
            derniere_video: RefCell::new(None),
            moi: RefCell::new(std::rc::Weak::new()),
            differes: Default::default(),
            modificateurs: Cell::new(ModifiersState::empty()),
        });
        *app_state.moi.borrow_mut() = Rc::downgrade(&app_state);

        accueil::generer(&app_state.donnees.borrow());
        if let Some(message) = secours::message() {
            app_state.gui.borrow_mut().afficher_message(message);
        }
        // Tout premier lancement : réglages guidés (pas dans les fenêtres d'applications web)
        if app.is_none() && !app_state.donnees.borrow().accueil_fait {
            app_state.gui.borrow_mut().bienvenue = Some(gui::Bienvenue::nouveau());
        }

        choisir_moteur(&app_state.donnees.borrow().moteur);
        let session = if *restaurer && app_state.donnees.borrow().restaurer_onglets {
            let donnees = app_state.donnees.borrow();
            let urls: Vec<Url> = donnees
                .session
                .iter()
                .filter_map(|u| Url::parse(u).ok())
                .collect();
            (!urls.is_empty()).then(|| (urls, donnees.session_onglet_actif))
        } else {
            None
        };
        match session {
            Some((urls, actif)) => {
                // Seul l'onglet affiché est chargé tout de suite ; les autres attendent
                // qu'on clique dessus (page minuscule avec juste le nom du site).
                let actif = actif.min(urls.len() - 1);
                for (i, url) in urls.into_iter().enumerate() {
                    if i == actif {
                        app_state.nouvel_onglet(url);
                    } else {
                        app_state.nouvel_onglet_differe(url);
                    }
                }
                app_state.activer(actif.min(app_state.webviews.borrow().len() - 1));
            }
            None => app_state.nouvel_onglet(premiere_page.clone()),
        }
        app_state.window.request_redraw();
        temps("onglets créés");
        *self = Self::Running(app_state);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
            if state.messages.lock().is_ok_and(|m| !m.is_empty()) {
                state.window.request_redraw();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Self::Running(state) = self else {
            if let WindowEvent::CloseRequested = event {
                event_loop.exit();
            }
            return;
        };
        state.servo.spin_event_loop();

        if let WindowEvent::CloseRequested = event {
            temps("fermeture demandée");
            event_loop.exit();
            return;
        }
        if state.quitter.get() {
            temps("fermeture (dernier onglet)");
            event_loop.exit();
            return;
        }
        let Some(webview) = state.webview_active() else {
            return;
        };

        // 1. Redimensionnement et dessin.
        match &event {
            WindowEvent::Resized(taille) => {
                // Fenêtre réduite : taille 0. Redimensionner le rendu à 0 fait planter
                // le pilote graphique, donc on attend que la fenêtre revienne.
                if taille.width > 0 && taille.height > 0 {
                    state.window_rendering_context.resize(*taille);
                    state.page_a_peindre.set(true);
                    state.window.request_redraw();
                }
                return;
            }
            WindowEvent::RedrawRequested if est_reduite(&state.window) => {
                return;
            }
            WindowEvent::RedrawRequested => {
                static PREMIERE: std::sync::Once = std::sync::Once::new();
                PREMIERE.call_once(|| temps("première image affichée"));
                let commandes = {
                    let mut gui = state.gui.borrow_mut();
                    if let Ok(mut messages) = state.messages.lock() {
                        for message in messages.drain(..) {
                            gui.afficher_message(message);
                        }
                    }
                    let onglets = state.webviews.borrow().clone();
                    let peut_installer = !state.mode_app
                        && onglets
                            .get(state.actif.get())
                            .is_some_and(|w| state.manifestes.borrow().contains_key(&w.id()));
                    gui.peut_installer = peut_installer;
                    let donnees = state.donnees.borrow();
                    // Les fenêtres de la page active sont sorties le temps du dessin.
                    let id_actif = onglets.get(state.actif.get()).map(|w| w.id());
                    let mut dialogues = id_actif
                        .and_then(|id| state.dialogues.borrow_mut().remove(&id))
                        .unwrap_or_default();
                    let commandes = gui.update(
                        &state.window,
                        &onglets,
                        state.actif.get(),
                        &donnees,
                        &mut dialogues,
                        state.page_a_peindre.replace(false),
                    );
                    if let Some(id) = id_actif {
                        if !dialogues.is_empty() {
                            let mut tous = state.dialogues.borrow_mut();
                            let liste = tous.entry(id).or_default();
                            // Garder aussi celles arrivées pendant le dessin.
                            dialogues.append(liste);
                            *liste = dialogues;
                        }
                    }
                    gui.paint(&state.window);
                    secours::image_dessinee();
                    commandes
                };
                for commande in commandes {
                    state.executer(commande);
                }
                return;
            }
            _ => {}
        }

        // 2. Le clavier va soit à la page, soit à la barre d'outils.
        if let WindowEvent::KeyboardInput { event: touche, .. } = &event {
            if state.gui.borrow().page_a_le_focus {
                let evenement =
                    keyutils::keyboard_event_from_winit(touche, state.modificateurs.get());
                if let Some(commande) = state.raccourci(&evenement) {
                    state.executer(commande);
                } else {
                    webview.notify_input_event(InputEvent::Keyboard(evenement));
                }
                return;
            }
            // Même quand on écrit dans la barre d'adresse, les raccourcis d'onglets marchent.
            let evenement = keyutils::keyboard_event_from_winit(touche, state.modificateurs.get());
            if let Some(
                commande @ (Commande::NouvelOnglet
                | Commande::FermerActif
                | Commande::OngletSuivant
                | Commande::OngletPrecedent
                | Commande::BasculerHistorique
                | Commande::OuvrirRecherche
                | Commande::BasculerPleinEcran),
            ) = state.raccourci(&evenement)
            {
                state.executer(commande);
                return;
            }
        }

        // 3. Tous les autres événements passent par egui (barre d'outils).
        let reponse = state
            .gui
            .borrow_mut()
            .on_window_event(&state.window, &event);
        if reponse.repaint {
            state.window.request_redraw();
        }

        // 4. Souris : envoyée à la page seulement si elle est sous la barre d'outils.
        match event {
            WindowEvent::ModifiersChanged(mods) => {
                state.modificateurs.set(mods.state());
            }
            WindowEvent::CursorMoved { position, .. } => {
                state
                    .position_souris
                    .set(DevicePoint::new(position.x as f32, position.y as f32));
                if let Some(point) = state.point_dans_page() {
                    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                        point.into(),
                    )));
                }
            }
            WindowEvent::MouseInput {
                state: etat,
                button,
                ..
            } => {
                let Some(point) = state.point_dans_page() else {
                    return;
                };
                if etat == ElementState::Pressed {
                    // Un clic dans la page lui rend le clavier.
                    state.gui.borrow_mut().page_a_le_focus = true;
                    webview.set_focused(true);
                }
                let bouton = match button {
                    winit::event::MouseButton::Left => MouseButton::Primary,
                    winit::event::MouseButton::Right => MouseButton::Secondary,
                    winit::event::MouseButton::Middle => MouseButton::Auxiliary,
                    winit::event::MouseButton::Back => MouseButton::Back,
                    winit::event::MouseButton::Forward => MouseButton::Forward,
                    winit::event::MouseButton::Other(n) => MouseButton::Other(n),
                };
                let action = match etat {
                    ElementState::Pressed => MouseButtonAction::Down,
                    ElementState::Released => MouseButtonAction::Up,
                };
                webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    bouton,
                    point.into(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(point) = state.point_dans_page() else {
                    return;
                };
                let (dx, dy, mode) = match delta {
                    MouseScrollDelta::LineDelta(dx, dy) => {
                        ((dx * 76.0) as f64, (dy * 76.0) as f64, WheelMode::DeltaLine)
                    }
                    MouseScrollDelta::PixelDelta(d) => (d.x, d.y, WheelMode::DeltaPixel),
                };
                let modificateurs =
                    keyutils::keyboard_modifiers_from_winit_modifiers(state.modificateurs.get());
                webview.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta {
                        x: dx,
                        y: dy,
                        z: 0.0,
                        mode,
                    },
                    point.into(),
                    modificateurs,
                )));
            }
            WindowEvent::Focused(actif) => {
                webview.set_focused(actif && state.gui.borrow().page_a_le_focus);
            }
            _ => (),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Waker(winit::event_loop::EventLoopProxy<WakerEvent>);

#[derive(Debug)]
struct WakerEvent;

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
    }
}

/// Permet aussi de réveiller la boucle depuis une tâche asynchrone (choix de fichier).
impl std::task::Wake for Waker {
    fn wake(self: Arc<Self>) {
        EventLoopWaker::wake(&*self);
    }
}

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(Self(self.0.clone()))
    }

    fn wake(&self) {
        if let Err(error) = self.0.send_event(WakerEvent) {
            warn!(?error, "Impossible de réveiller la boucle d'événements");
        }
    }
}

/// Fait d'Osmium Browser le navigateur par défaut (liens http/https et pages HTML).
fn definir_par_defaut() -> bool {
    const FICHIER: &str = "osmium-browser.desktop";
    let mut ok = hote::commande("xdg-settings")
        .args(["set", "default-web-browser", FICHIER])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    // Certains bureaux (Hyprland…) ne lisent que la table des types : on la remplit aussi.
    for genre in ["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml"] {
        ok |= hote::commande("xdg-mime")
            .args(["default", FICHIER, genre])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_adresse_complete() {
        assert_eq!(
            adresse_depuis_saisie("https://servo.org").as_str(),
            "https://servo.org/"
        );
    }

    #[test]
    fn saisie_nom_de_domaine() {
        assert_eq!(
            adresse_depuis_saisie("servo.org").as_str(),
            "https://servo.org/"
        );
    }

    #[test]
    fn saisie_chemin_de_fichier() {
        let dossier = std::env::temp_dir().join("osmium essai é");
        std::fs::create_dir_all(&dossier).unwrap();
        let fichier = dossier.join("page.html");
        std::fs::write(&fichier, "<p>ok</p>").unwrap();
        let url = adresse_depuis_saisie(fichier.to_str().unwrap());
        assert_eq!(url.scheme(), "file");
        assert_eq!(url.to_file_path().unwrap(), fichier);
        // Un chemin qui n'existe pas reste une recherche
        assert_eq!(adresse_depuis_saisie("/nexiste/pas").host_str(), Some("duckduckgo.com"));
    }

    #[test]
    fn saisie_recherche() {
        assert_eq!(
            adresse_depuis_saisie("météo rennes").as_str(),
            "https://duckduckgo.com/?q=m%C3%A9t%C3%A9o+rennes"
        );
    }
}

/// Script de recherche dans la page : sélectionne le résultat suivant (ou précédent)
/// et renvoie « 3/12 ». Ne modifie pas la page (utilise la sélection de texte).
fn script_recherche(texte: &str, arriere: bool) -> String {
    let q = serde_json::to_string(texte).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function (q, arriere) {{
    var st = window.__osmiumRecherche;
    if (!st || st.q !== q) {{
        st = window.__osmiumRecherche = {{ q: q, i: -1, r: [] }};
        if (q && document.body) {{
            var lq = q.toLowerCase();
            var w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
            var n;
            while ((n = w.nextNode()) && st.r.length < 1000) {{
                var p = n.parentElement;
                if (p && /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE)$/.test(p.tagName)) continue;
                var t = n.data.toLowerCase(), k = t.indexOf(lq);
                while (k >= 0 && st.r.length < 1000) {{ st.r.push([n, k]); k = t.indexOf(lq, k + lq.length); }}
            }}
        }}
    }}
    var sel = window.getSelection();
    if (sel) sel.removeAllRanges();
    var marque = document.getElementById('__osmium_surlignage');
    if (!st.r.length) {{ if (marque) marque.remove(); return q ? '0/0' : ''; }}
    st.i = arriere ? (st.i <= 0 ? st.r.length - 1 : st.i - 1) : (st.i + 1) % st.r.length;
    var m = st.r[st.i];
    try {{
        var r = document.createRange();
        r.setStart(m[0], m[1]);
        r.setEnd(m[0], m[1] + q.length);
        if (m[0].parentElement) m[0].parentElement.scrollIntoView({{ block: 'center' }});
        // Surlignage aux couleurs d'Osmium (la sélection du texte reste grise tant que le
        // clavier est dans la barre de recherche) : un cadre posé par-dessus le mot.
        var b = r.getBoundingClientRect();
        if (!marque) {{
            marque = document.createElement('div');
            marque.id = '__osmium_surlignage';
            marque.style.cssText = 'position:absolute;pointer-events:none;z-index:2147483647;'
                + 'background:rgba(155,107,255,0.40);outline:2px solid #9b6bff;border-radius:3px;'
                + 'box-shadow:0 0 10px rgba(91,124,255,0.7);';
            document.documentElement.appendChild(marque);
        }}
        marque.style.left = (b.left + window.scrollX - 2) + 'px';
        marque.style.top = (b.top + window.scrollY - 1) + 'px';
        marque.style.width = (b.width + 4) + 'px';
        marque.style.height = (b.height + 2) + 'px';
    }} catch (e) {{}}
    return (st.i + 1) + '/' + st.r.length;
}})({q}, {arriere})"#
    )
}

/// Diagnostic : pour chaque erreur JavaScript (les 5 premières différentes), écrit la pile
/// d'appels et 300 caractères du code autour de l'endroit fautif.
const SCRIPT_DIAGNOSTIC: &str = r#"
(function () {
    if (window.__osmiumDiag) return;
    window.__osmiumDiag = true;
    var vues = {}, n = 0;
    function extrait(fichier, ligne, colonne, entete) {
        fetch(fichier).then(function (r) { return r.text(); }).then(function (texte) {
            var l = texte.split('\n')[ligne - 1] || '';
            console.log('[DIAG] ' + entete + ' | code autour de ' + ligne + ':' + colonne + ' => '
                + l.substring(Math.max(0, colonne - 200), colonne + 100));
        }).catch(function (e) { console.log('[DIAG] lecture impossible : ' + e); });
    }
    window.addEventListener('error', function (ev) {
        var cle = ev.filename + ':' + ev.lineno + ':' + ev.colno + ':' + ev.message;
        if (vues[cle] || n >= 5) return;
        vues[cle] = true; n++;
        var err = ev.error;
        var entete = 'message=' + ev.message + ' | type=' + (err && err.constructor && err.constructor.name)
            + ' | texte=' + (err && (err.message || String(err))) + ' | pile=' + (err && err.stack);
        console.log('[DIAG] ' + entete);
        if (ev.filename) extrait(ev.filename, ev.lineno, ev.colno, 'erreur ' + n);
    }, true);
    window.addEventListener('unhandledrejection', function (ev) {
        if (n >= 10) return; n++;
        var r = ev.reason;
        console.log('[DIAG] promesse rejetée : ' + (r && (r.stack || r.message || String(r))));
    });
    console.log('[DIAG] diagnostic actif sur ' + location.href);
    // Photo de la page 10 s plus tard : combien d'éléments, et où sont les résultats YouTube.
    setTimeout(function () {
        try {
            var tous = document.querySelectorAll('*').length;
            var infos = ['éléments=' + tous];
            ['ytd-app', 'ytd-search', 'ytd-section-list-renderer', 'ytd-item-section-renderer',
             'ytd-video-renderer', 'ytd-continuation-item-renderer', 'tp-yt-paper-spinner']
                .forEach(function (nom) {
                    var l = document.querySelectorAll(nom);
                    var t = nom + '=' + l.length;
                    if (l.length) {
                        var r = l[0].getBoundingClientRect();
                        t += '(' + Math.round(r.width) + 'x' + Math.round(r.height)
                            + ' en ' + Math.round(r.left) + ',' + Math.round(r.top)
                            + ' ' + getComputedStyle(l[0]).display + ')';
                    }
                    infos.push(t);
                });
            infos.push('customElements=' + (window.customElements ? 'oui' : 'non'));
            infos.push('attachShadow=' + (Element.prototype.attachShadow ? 'oui' : 'non'));
            console.log('[DIAG] état après 10 s : ' + infos.join(' | '));
            // Chaîne des parents (en suivant les <slot> du Shadow DOM) depuis la liste des
            // résultats : le premier parent de taille 0 ou caché montre où l'affichage casse.
            var el = document.querySelector('ytd-section-list-renderer');
            var chaine = [], garde = 0;
            while (el && (el.nodeType === 1 || el.nodeType === 11) && garde++ < 40) {
                var nom = (el.nodeType === 11) ? '#shadow-root' : el.tagName.toLowerCase()
                    + (el.id ? '#' + el.id : '') + (el.getAttribute && el.getAttribute('name') ? '[name=' + el.getAttribute('name') + ']' : '');
                if (el.nodeType === 1) {
                    var b = el.getBoundingClientRect(), cs = getComputedStyle(el);
                    nom += '(' + Math.round(b.width) + 'x' + Math.round(b.height) + ' ' + cs.display
                        + (cs.visibility !== 'visible' ? ' ' + cs.visibility : '') + ')';
                }
                chaine.push(nom);
                if (el.nodeType === 11) { el = el.host; continue; }
                el = el.assignedSlot || el.parentNode;
            }
            console.log('[DIAG] chaîne : ' + chaine.join(' < '));
            // Premier parent caché (display:none) : pourquoi ? Attributs, style, et règles CSS
            // qui le visent avec display:none.
            var cache = null;
            for (var p = document.querySelector('ytd-section-list-renderer'); p && p.nodeType === 1;
                 p = p.assignedSlot || p.parentElement || (p.getRootNode && p.getRootNode().host)) {
                if (getComputedStyle(p).display === 'none') { cache = p; break; }
            }
            if (cache) {
                var attrs = [];
                for (var i = 0; i < cache.attributes.length; i++)
                    attrs.push(cache.attributes[i].name + '="' + String(cache.attributes[i].value).substring(0, 40) + '"');
                var defini = '?';
                try { defini = cache.matches(':defined') ? 'oui' : 'non'; } catch (e) { defini = 'erreur ' + e; }
                var regles = [];
                function fouiller(feuilles, ou) {
                    for (var f = 0; f < feuilles.length && regles.length < 8; f++) {
                        var liste;
                        try { liste = feuilles[f].cssRules; } catch (e) { continue; }
                        if (!liste) continue;
                        for (var r = 0; r < liste.length && regles.length < 8; r++) {
                            var regle = liste[r];
                            if (!regle.selectorText || !regle.style) continue;
                            if (regle.style.display !== 'none') continue;
                            var ok = false;
                            try { ok = cache.matches(regle.selectorText); } catch (e) { ok = 'sélecteur refusé'; }
                            if (ok) regles.push(ou + ' « ' + regle.selectorText.substring(0, 150) + ' »' + (ok === true ? '' : ' (' + ok + ')'));
                        }
                    }
                }
                fouiller(document.styleSheets, 'page');
                var racine = cache.getRootNode && cache.getRootNode();
                if (racine && racine !== document && racine.styleSheets) fouiller(racine.styleSheets, 'shadow');
                if (racine && racine.adoptedStyleSheets) fouiller(racine.adoptedStyleSheets, 'adopté');
                if (document.adoptedStyleSheets) fouiller(document.adoptedStyleSheets, 'adopté page');
                console.log('[DIAG] caché : ' + cache.tagName.toLowerCase() + ' | défini=' + defini
                    + ' | attributs: ' + attrs.join(' ') + ' | style="' + (cache.getAttribute('style') || '') + '"'
                    + ' | règles display:none : ' + (regles.join(' ; ') || 'aucune trouvée'));
            }
        } catch (e) { console.log('[DIAG] état impossible : ' + e); }
    }, 10000);
})();
"#;

const SCRIPT_FIN_RECHERCHE: &str =
    "window.__osmiumRecherche = null; var s = window.getSelection(); if (s) s.removeAllRanges(); \
     var m = document.getElementById('__osmium_surlignage'); if (m) m.remove();";
