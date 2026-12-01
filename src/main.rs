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

mod donnees;
mod gui;
mod keyutils;

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::rc::Rc;

use euclid::Scale;
use servo::{
    DevicePoint, EventLoopWaker, InputEvent, Key, KeyState, Modifiers, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, NamedKey, OffscreenRenderingContext,
    RenderingContext, Servo, ServoBuilder, WebView, WebViewBuilder, WheelDelta, WheelEvent,
    WheelMode, WindowRenderingContext,
};
use tracing::warn;
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

use crate::donnees::Donnees;
use crate::gui::{Commande, Gui};

/// Nom affiché dans la barre de titre.
#[cfg(not(feature = "plus"))]
const NOM_NAVIGATEUR: &str = "Osmium Browser";
#[cfg(feature = "plus")]
const NOM_NAVIGATEUR: &str = "Osmium Browser+";

/// Page d'accueil par défaut.
const PAGE_ACCUEIL: &str = "https://duckduckgo.com/";

/// Moteur de recherche utilisé quand le texte saisi n'est pas une adresse.
const RECHERCHE: &str = "https://duckduckgo.com/?q=";

fn main() -> Result<(), Box<dyn Error>> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("Impossible d'installer le fournisseur de cryptographie");

    let premiere_page = std::env::args()
        .nth(1)
        .map(|texte| adresse_depuis_saisie(&texte))
        .unwrap_or_else(|| Url::parse(PAGE_ACCUEIL).expect("Page d'accueil invalide"));

    let event_loop = EventLoop::with_user_event()
        .build()
        .expect("Impossible de créer la boucle d'événements");
    let mut app = App::Initial {
        waker: Waker::new(&event_loop),
        premiere_page,
    };
    Ok(event_loop.run_app(&mut app)?)
}

/// Transforme ce que tape l'utilisateur en adresse :
/// une URL complète, un nom de domaine, ou sinon une recherche.
fn adresse_depuis_saisie(texte: &str) -> Url {
    let texte = texte.trim();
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
    let mut url = Url::parse(RECHERCHE).expect("URL de recherche invalide");
    url.query_pairs_mut().clear().append_pair("q", texte);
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
    /// Dernière position connue de la souris dans la fenêtre (pixels physiques).
    position_souris: Cell<DevicePoint>,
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
        self.gui.borrow_mut().onglet_change();
        self.window.request_redraw();
    }

    /// Ferme l'onglet numéro `index`. Fermer le dernier onglet quitte le navigateur.
    fn fermer(&self, index: usize) {
        let restants = {
            let mut webviews = self.webviews.borrow_mut();
            if index >= webviews.len() {
                return;
            }
            webviews.remove(index);
            webviews.len()
        };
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
                self.nouvel_onglet(Url::parse(PAGE_ACCUEIL).expect("Page d'accueil invalide"));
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
                self.window.request_redraw();
                return;
            }
            Commande::OuvrirDansNouvelOnglet(texte) => {
                self.nouvel_onglet(adresse_depuis_saisie(&texte));
                return;
            }
            Commande::FocusAdresse => {
                self.gui.borrow_mut().demander_focus_adresse();
                self.window.request_redraw();
                return;
            }
            _ => {}
        }

        let Some(webview) = self.webview_active() else {
            return;
        };
        match commande {
            Commande::Precedent => {
                webview.go_back(1);
            }
            Commande::Suivant => {
                webview.go_forward(1);
            }
            Commande::Recharger => webview.reload(),
            Commande::Accueil => {
                webview.load(Url::parse(PAGE_ACCUEIL).expect("Page d'accueil invalide"))
            }
            Commande::Aller(texte) => {
                if !texte.trim().is_empty() {
                    webview.load(adresse_depuis_saisie(&texte));
                }
            }
            Commande::BasculerFavori => {
                if let Some(url) = webview.url() {
                    let mut donnees = self.donnees.borrow_mut();
                    donnees.basculer_favori(&url, webview.page_title());
                    donnees.sauvegarder();
                }
                self.window.request_redraw();
            }
            _ => return,
        }
        webview.set_focused(true);
    }

    fn mettre_a_jour_titre(&self, titre: Option<String>) {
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
            _ => return None,
        })
    }
}

impl servo::WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _: WebView) {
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

    /// Page chargée : on l'ajoute à l'historique.
    fn notify_load_status_changed(&self, webview: WebView, statut: servo::LoadStatus) {
        if statut == servo::LoadStatus::Complete {
            if let (Some(url), Ok(mut donnees)) = (webview.url(), self.donnees.try_borrow_mut()) {
                if donnees.ajouter_visite(&url, webview.page_title()) {
                    donnees.sauvegarder();
                }
            }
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
    Initial { waker: Waker, premiere_page: Url },
    Running(Rc<AppState>),
}

impl ApplicationHandler<WakerEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let Self::Initial {
            waker,
            premiere_page,
        } = self
        else {
            return;
        };

        let display_handle = event_loop
            .display_handle()
            .expect("Impossible d'obtenir l'affichage");
        // Fenêtre maximisée : elle s'adapte à la taille de l'écran.
        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title(NOM_NAVIGATEUR)
                    .with_inner_size(LogicalSize::new(1280.0, 800.0))
                    .with_maximized(true),
            )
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
        );

        let servo = ServoBuilder::default()
            .event_loop_waker(Box::new(waker.clone()))
            .build();
        servo.setup_logging();

        let app_state = Rc::new(AppState {
            window,
            servo,
            window_rendering_context,
            rendering_context,
            gui: RefCell::new(gui),
            webviews: Default::default(),
            actif: Cell::new(0),
            quitter: Cell::new(false),
            donnees: RefCell::new(Donnees::charger()),
            position_souris: Cell::new(DevicePoint::zero()),
            modificateurs: Cell::new(ModifiersState::empty()),
        });

        app_state.nouvel_onglet(premiere_page.clone());
        app_state.window.request_redraw();
        *self = Self::Running(app_state);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: WakerEvent) {
        if let Self::Running(state) = self {
            state.servo.spin_event_loop();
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
            event_loop.exit();
            return;
        }
        if state.quitter.get() {
            event_loop.exit();
            return;
        }
        let Some(webview) = state.webview_active() else {
            return;
        };

        // 1. Redimensionnement et dessin.
        match &event {
            WindowEvent::Resized(taille) => {
                state.window_rendering_context.resize(*taille);
                state.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let commandes = {
                    let mut gui = state.gui.borrow_mut();
                    let onglets = state.webviews.borrow().clone();
                    let donnees = state.donnees.borrow();
                    let commandes =
                        gui.update(&state.window, &onglets, state.actif.get(), &donnees);
                    gui.paint(&state.window);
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
                | Commande::BasculerHistorique),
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
struct Waker(winit::event_loop::EventLoopProxy<WakerEvent>);

#[derive(Debug)]
struct WakerEvent;

impl Waker {
    fn new(event_loop: &EventLoop<WakerEvent>) -> Self {
        Self(event_loop.create_proxy())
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
    fn saisie_recherche() {
        assert_eq!(
            adresse_depuis_saisie("météo rennes").as_str(),
            "https://duckduckgo.com/?q=m%C3%A9t%C3%A9o+rennes"
        );
    }
}
