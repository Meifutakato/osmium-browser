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
    webviews: RefCell<Vec<WebView>>,
    /// Dernière position connue de la souris dans la fenêtre (pixels physiques).
    position_souris: Cell<DevicePoint>,
    /// Touches de modification enfoncées (Ctrl, Alt, Maj, Super).
    modificateurs: Cell<ModifiersState>,
}

impl AppState {
    fn webview_active(&self) -> Option<WebView> {
        self.webviews.borrow().last().cloned()
    }

    /// Hauteur de la barre d'outils en pixels physiques.
    fn hauteur_barre_px(&self) -> f32 {
        self.gui.borrow().hauteur_barre() * self.window.scale_factor() as f32
    }

    /// Position de la souris relative à la page (sous la barre d'outils),
    /// ou `None` si la souris est sur la barre d'outils.
    fn point_dans_page(&self) -> Option<DevicePoint> {
        let p = self.position_souris.get();
        let hauteur = self.hauteur_barre_px();
        (p.y >= hauteur).then(|| DevicePoint::new(p.x, p.y - hauteur))
    }

    fn executer(&self, webview: &WebView, commande: Commande) {
        match commande {
            Commande::Precedent => {
                webview.go_back(1);
            }
            Commande::Suivant => {
                webview.go_forward(1);
            }
            Commande::Recharger => webview.reload(),
            Commande::Aller(texte) => {
                if !texte.trim().is_empty() {
                    webview.load(adresse_depuis_saisie(&texte));
                }
            }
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

    /// Raccourcis clavier du navigateur. Renvoie `true` si la touche a été utilisée.
    fn raccourci(&self, webview: &WebView, evenement: &servo::KeyboardEvent) -> bool {
        let ev = &evenement.event;
        if ev.state != KeyState::Down {
            return false;
        }
        let alt = ev.modifiers.contains(Modifiers::ALT);
        let ctrl = ev.modifiers.contains(Modifiers::CONTROL);
        match &ev.key {
            // Alt + ← : page précédente
            Key::Named(NamedKey::ArrowLeft) if alt => {
                webview.go_back(1);
                true
            }
            // Alt + → : page suivante
            Key::Named(NamedKey::ArrowRight) if alt => {
                webview.go_forward(1);
                true
            }
            // F5 ou Ctrl + R : recharger
            Key::Named(NamedKey::F5) => {
                webview.reload();
                true
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("r") => {
                webview.reload();
                true
            }
            // Ctrl + L : aller dans la barre d'adresse
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("l") => {
                self.gui.borrow_mut().demander_focus_adresse();
                self.window.request_redraw();
                true
            }
            // Alt + Début : page d'accueil
            Key::Named(NamedKey::Home) if alt => {
                webview.load(Url::parse(PAGE_ACCUEIL).expect("Page d'accueil invalide"));
                true
            }
            _ => false,
        }
    }
}

impl servo::WebViewDelegate for AppState {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }

    fn notify_page_title_changed(&self, _: WebView, titre: Option<String>) {
        self.mettre_a_jour_titre(titre);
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
            position_souris: Cell::new(DevicePoint::zero()),
            modificateurs: Cell::new(ModifiersState::empty()),
        });

        let webview = WebViewBuilder::new(&app_state.servo, app_state.rendering_context.clone())
            .url(premiere_page.clone())
            .hidpi_scale_factor(Scale::new(app_state.window.scale_factor() as f32))
            .delegate(app_state.clone())
            .build();
        webview.set_focused(true);

        app_state.webviews.borrow_mut().push(webview);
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
                    let commandes = gui.update(&state.window, &webview);
                    gui.paint(&state.window);
                    commandes
                };
                for commande in commandes {
                    state.executer(&webview, commande);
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
                if !state.raccourci(&webview, &evenement) {
                    webview.notify_input_event(InputEvent::Keyboard(evenement));
                }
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
