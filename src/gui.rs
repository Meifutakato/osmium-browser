/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Interface d'Osmium Browser dessinée avec egui : boutons ← → ⟳ et barre d'adresse.
//!
//! Fonctionnement (même principe que servoshell, le navigateur de démonstration de Servo) :
//! 1. Servo dessine la page dans une image hors écran (`OffscreenRenderingContext`).
//! 2. egui dessine la barre d'outils, puis colle l'image de la page en dessous.

use std::rc::Rc;
use std::sync::Arc;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Key, LayerId, PaintCallback, Panel, Vec2};
use egui_glow::{CallbackFn, EguiGlow};
use egui_winit::EventResponse;
use euclid::{Point2D, Rect, Size2D};
use servo::{LoadStatus, OffscreenRenderingContext, RenderingContext, WebView};
use winit::dpi::PhysicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

/// Action demandée par l'utilisateur (barre d'outils, onglets ou raccourci clavier).
pub enum Commande {
    Precedent,
    Suivant,
    Recharger,
    Accueil,
    Aller(String),
    FocusAdresse,
    NouvelOnglet,
    Activer(usize),
    Fermer(usize),
    FermerActif,
    OngletSuivant,
    OngletPrecedent,
}

/// Longueur maximale du titre affiché dans un onglet.
const LONGUEUR_TITRE_ONGLET: usize = 24;

/// Texte affiché dans un onglet : le titre de la page, sinon le site, sinon « Nouvel onglet ».
fn titre_onglet(webview: &WebView) -> String {
    let titre = webview
        .page_title()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| webview.url().and_then(|u| u.host_str().map(str::to_string)))
        .unwrap_or_else(|| "Nouvel onglet".to_string());
    let titre = titre.trim();
    if titre.chars().count() > LONGUEUR_TITRE_ONGLET {
        let court: String = titre.chars().take(LONGUEUR_TITRE_ONGLET - 1).collect();
        format!("{court}…")
    } else {
        titre.to_string()
    }
}

pub struct Gui {
    rendering_context: Rc<OffscreenRenderingContext>,
    context: EguiGlow,
    /// Hauteur de la barre d'outils, en points egui (pixels logiques).
    hauteur_barre: f32,
    /// Texte de la barre d'adresse.
    adresse: String,
    /// L'utilisateur a modifié l'adresse sans valider : on ne l'écrase pas.
    adresse_modifiee: bool,
    /// Ctrl+L a été pressé : donner le focus à la barre d'adresse au prochain dessin.
    focus_adresse_demande: bool,
    /// La barre d'adresse vient de recevoir le focus : tout sélectionner
    /// dès que le bouton de la souris est relâché.
    selection_en_attente: bool,
    /// Le clavier va à la page web (true) ou à la barre d'outils (false).
    pub page_a_le_focus: bool,
}

impl Drop for Gui {
    fn drop(&mut self) {
        let _ = self.rendering_context.make_current();
        self.context.destroy();
    }
}

impl Gui {
    pub fn new(
        event_loop: &ActiveEventLoop,
        rendering_context: Rc<OffscreenRenderingContext>,
        adresse_initiale: &str,
    ) -> Self {
        rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");
        let context = EguiGlow::new(
            event_loop,
            rendering_context.glow_gl_api(),
            None,
            None,
            false,
        );
        context.egui_ctx.options_mut(|options| {
            options.zoom_with_keyboard = false;
            options.fallback_theme = egui::Theme::Dark;
            options.theme_preference = egui::ThemePreference::Dark;
        });
        appliquer_theme_osmium(&context.egui_ctx);

        Self {
            rendering_context,
            context,
            hauteur_barre: 0.0,
            adresse: adresse_initiale.to_string(),
            adresse_modifiee: false,
            focus_adresse_demande: false,
            selection_en_attente: false,
            page_a_le_focus: true,
        }
    }

    /// Transmet un événement de la fenêtre à egui.
    pub fn on_window_event(&mut self, window: &Window, event: &WindowEvent) -> EventResponse {
        self.context.on_window_event(window, event)
    }

    /// Hauteur de la barre d'outils en points (pixels logiques).
    pub fn hauteur_barre(&self) -> f32 {
        self.hauteur_barre
    }

    /// Un autre onglet est affiché : la barre d'adresse doit montrer sa page.
    pub fn onglet_change(&mut self) {
        self.adresse_modifiee = false;
    }

    /// Demande le focus sur la barre d'adresse (raccourci Ctrl+L).
    pub fn demander_focus_adresse(&mut self) {
        self.focus_adresse_demande = true;
        self.page_a_le_focus = false;
    }

    /// Construit l'interface pour cette image et renvoie les actions demandées.
    pub fn update(&mut self, window: &Window, onglets: &[WebView], actif: usize) -> Vec<Commande> {
        self.rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");

        let mut commandes = Vec::new();
        let Some(webview) = onglets.get(actif) else {
            return commandes;
        };
        let titres: Vec<String> = onglets.iter().map(titre_onglet).collect();

        // Met à jour l'adresse affichée, sauf si l'utilisateur est en train de la modifier.
        if !self.adresse_modifiee {
            if let Some(url) = webview.url() {
                self.adresse = url.to_string();
            }
        }
        let peut_reculer = webview.can_go_back();
        let peut_avancer = webview.can_go_forward();
        let en_chargement = matches!(
            webview.load_status(),
            LoadStatus::Started | LoadStatus::HeadParsed
        );

        let Self {
            rendering_context,
            context,
            hauteur_barre,
            adresse,
            adresse_modifiee,
            focus_adresse_demande,
            selection_en_attente,
            page_a_le_focus,
        } = self;

        context.run(window, |ctx| {
            // Barre d'onglets
            let cadre_onglets = egui::Frame::default()
                .fill(OSMIUM_FOND_ONGLETS)
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 6,
                    bottom: 0,
                });
            Panel::top("onglets")
                .frame(cadre_onglets)
                .show_inside(ctx, |ui| {
                    egui::ScrollArea::horizontal()
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (index, titre) in titres.iter().enumerate() {
                                    let onglet = ui
                                        .add(
                                            egui::Button::new(titre.as_str())
                                                .selected(index == actif)
                                                .min_size(Vec2 { x: 160.0, y: 32.0 }),
                                        )
                                        .on_hover_text(titre);
                                    if onglet.clicked() {
                                        commandes.push(Commande::Activer(index));
                                    }
                                    // Clic molette sur un onglet : le fermer
                                    if onglet.middle_clicked() {
                                        commandes.push(Commande::Fermer(index));
                                    }
                                    if ui
                                        .add(bouton("×"))
                                        .on_hover_text("Fermer l'onglet (Ctrl+W)")
                                        .clicked()
                                    {
                                        commandes.push(Commande::Fermer(index));
                                    }
                                    ui.separator();
                                }
                                if ui
                                    .add(bouton("+"))
                                    .on_hover_text("Nouvel onglet (Ctrl+T)")
                                    .clicked()
                                {
                                    commandes.push(Commande::NouvelOnglet);
                                }
                            });
                        });
                });

            let frame = egui::Frame::default()
                .fill(ctx.style().visuals.window_fill)
                .inner_margin(egui::Margin::symmetric(8, 6));
            let barre = Panel::top("barre_outils")
                .frame(frame)
                .show_inside(ctx, |ui| {
                    ui.allocate_ui_with_layout(
                        ui.available_size(),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            if ui
                                .add_enabled(peut_reculer, bouton("⏴"))
                                .on_hover_text("Précédent (Alt+←)")
                                .clicked()
                            {
                                *adresse_modifiee = false;
                                commandes.push(Commande::Precedent);
                            }
                            if ui
                                .add_enabled(peut_avancer, bouton("⏵"))
                                .on_hover_text("Suivant (Alt+→)")
                                .clicked()
                            {
                                *adresse_modifiee = false;
                                commandes.push(Commande::Suivant);
                            }
                            let texte_recharger = if en_chargement { "⏳" } else { "↻" };
                            if ui
                                .add(bouton(texte_recharger))
                                .on_hover_text("Recharger (F5)")
                                .clicked()
                            {
                                *adresse_modifiee = false;
                                commandes.push(Commande::Recharger);
                            }
                            ui.add_space(4.0);

                            let id_adresse = egui::Id::new("barre_adresse");
                            let champ = ui.add_sized(
                                ui.available_size(),
                                egui::TextEdit::singleline(adresse)
                                    .id(id_adresse)
                                    .hint_text("Rechercher ou saisir une adresse")
                                    .margin(egui::Margin::symmetric(12, 7)),
                            );

                            if champ.changed() {
                                *adresse_modifiee = true;
                            }
                            if *focus_adresse_demande {
                                *focus_adresse_demande = false;
                                champ.request_focus();
                            }
                            // Tout sélectionner quand on clique dans la barre (comme Firefox).
                            // Le clic place lui-même le curseur pendant qu'on appuie : on attend
                            // donc que le bouton soit relâché, sinon la sélection est écrasée.
                            if champ.gained_focus() {
                                *page_a_le_focus = false;
                                *selection_en_attente = true;
                            }
                            let bouton_appuye = ui.input(|i| i.pointer.any_down());
                            if *selection_en_attente && champ.has_focus() && !bouton_appuye {
                                *selection_en_attente = false;
                                if let Some(mut etat) = TextEditState::load(ui.ctx(), id_adresse) {
                                    etat.cursor.set_char_range(Some(CCursorRange::two(
                                        CCursor::new(0),
                                        CCursor::new(adresse.chars().count()),
                                    )));
                                    etat.store(ui.ctx(), id_adresse);
                                }
                                ui.ctx().request_repaint();
                            }
                            if !champ.has_focus() {
                                *selection_en_attente = false;
                            }
                            if champ.lost_focus() {
                                if ui.input(|i| i.key_pressed(Key::Enter)) {
                                    *adresse_modifiee = false;
                                    commandes.push(Commande::Aller(adresse.clone()));
                                    *page_a_le_focus = true;
                                } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                                    // Échap : annule la saisie.
                                    *adresse_modifiee = false;
                                    *page_a_le_focus = true;
                                }
                            }
                        },
                    );
                });
            *hauteur_barre = barre.response.rect.max.y;

            // Le reste de la fenêtre est pour la page web.
            let zone_page = ctx.available_rect_before_wrap();
            let echelle = ctx.pixels_per_point();
            let largeur = (zone_page.width() * echelle).round();
            let hauteur = (zone_page.height() * echelle).round();
            let actuelle = webview.size();
            if (largeur != actuelle.width || hauteur != actuelle.height)
                && largeur >= 1.0
                && hauteur >= 1.0
            {
                webview.resize(PhysicalSize::new(largeur as u32, hauteur as u32));
            }

            // Servo dessine la page dans son image hors écran…
            let _ = rendering_context.make_current();
            webview.paint();
            rendering_context.present();

            // … puis egui colle cette image sous la barre d'outils.
            if let Some(dessiner_page) = rendering_context.render_to_parent_callback() {
                ctx.layer_painter(LayerId::background()).add(PaintCallback {
                    rect: zone_page,
                    callback: Arc::new(CallbackFn::new(move |info, painter| {
                        let clip = info.viewport_in_pixels();
                        let rect = Rect::new(
                            Point2D::new(clip.left_px, clip.from_bottom_px),
                            Size2D::new(clip.width_px, clip.height_px),
                        );
                        dessiner_page(painter.gl(), rect)
                    })),
                });
            }
        });

        if self.context.egui_ctx.has_requested_repaint() {
            window.request_redraw();
        }
        commandes
    }

    /// Affiche à l'écran ce qui a été construit par `update`.
    pub fn paint(&mut self, window: &Window) {
        self.rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");
        self.rendering_context
            .parent_context()
            .prepare_for_rendering();
        self.context.paint(window);
        self.rendering_context.parent_context().present();
    }
}

/// Bouton sans cadre de la barre d'outils.
fn bouton(texte: &str) -> egui::Button<'_> {
    egui::Button::new(texte)
        .frame(false)
        .min_size(Vec2 { x: 32.0, y: 32.0 })
}

// Couleurs d'OsmiumOS (reprises de l'interface du système : bleu nuit + dégradé bleu/violet).
const OSMIUM_FOND: egui::Color32 = egui::Color32::from_rgb(0x0d, 0x12, 0x33);
const OSMIUM_FOND_ONGLETS: egui::Color32 = egui::Color32::from_rgb(0x08, 0x0b, 0x24);
const OSMIUM_CHAMP: egui::Color32 = egui::Color32::from_rgb(0x17, 0x1e, 0x47);
const OSMIUM_SURVOL: egui::Color32 = egui::Color32::from_rgb(0x1f, 0x29, 0x5c);
const OSMIUM_ACTIF: egui::Color32 = egui::Color32::from_rgb(0x2b, 0x37, 0x78);
const OSMIUM_BLEU: egui::Color32 = egui::Color32::from_rgb(0x5b, 0x7c, 0xff);
const OSMIUM_VIOLET: egui::Color32 = egui::Color32::from_rgb(0x9b, 0x6b, 0xff);
const OSMIUM_TEXTE: egui::Color32 = egui::Color32::from_rgb(0xe6, 0xe9, 0xff);
const OSMIUM_TEXTE_DOUX: egui::Color32 = egui::Color32::from_rgb(0x9a, 0xa3, 0xd6);

/// Thème sombre aux couleurs d'OsmiumOS : coins arrondis, boutons plus grands.
fn appliquer_theme_osmium(ctx: &egui::Context) {
    use egui::{CornerRadius, FontId, Stroke, TextStyle};

    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = OSMIUM_FOND;
        v.window_fill = OSMIUM_FOND;
        v.faint_bg_color = OSMIUM_FOND_ONGLETS;
        v.extreme_bg_color = OSMIUM_CHAMP;
        v.hyperlink_color = OSMIUM_BLEU;
        v.override_text_color = Some(OSMIUM_TEXTE);
        v.selection.bg_fill = OSMIUM_BLEU;
        v.selection.stroke = Stroke::new(1.0, egui::Color32::WHITE);
        v.text_cursor.stroke = Stroke::new(2.0, OSMIUM_VIOLET);

        let arrondi = CornerRadius::same(10);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = OSMIUM_FOND;
        w.noninteractive.bg_stroke = Stroke::new(1.0, OSMIUM_SURVOL);
        w.noninteractive.fg_stroke = Stroke::new(1.0, OSMIUM_TEXTE_DOUX);
        w.noninteractive.corner_radius = arrondi;

        w.inactive.bg_fill = OSMIUM_CHAMP;
        w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0, OSMIUM_TEXTE);
        w.inactive.corner_radius = arrondi;

        w.hovered.bg_fill = OSMIUM_SURVOL;
        w.hovered.weak_bg_fill = OSMIUM_SURVOL;
        w.hovered.bg_stroke = Stroke::new(1.0, OSMIUM_BLEU);
        w.hovered.fg_stroke = Stroke::new(1.5, egui::Color32::WHITE);
        w.hovered.corner_radius = arrondi;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = OSMIUM_ACTIF;
        w.active.weak_bg_fill = OSMIUM_ACTIF;
        w.active.bg_stroke = Stroke::new(1.0, OSMIUM_VIOLET);
        w.active.fg_stroke = Stroke::new(1.5, egui::Color32::WHITE);
        w.active.corner_radius = arrondi;
        w.active.expansion = 0.0;

        w.open = w.active.clone();

        // Texte un peu plus grand que celui d'egui par défaut.
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(15.0));
        style.spacing.item_spacing = Vec2 { x: 6.0, y: 4.0 };
        style.spacing.button_padding = Vec2 { x: 10.0, y: 6.0 };
    });
}
