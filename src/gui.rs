/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Interface d'Osmium Browser dessinée avec egui : boutons ← → ⟳ et barre d'adresse.
//!
//! Fonctionnement (même principe que servoshell, le navigateur de démonstration de Servo) :
//! 1. Servo dessine la page dans une image hors écran (`OffscreenRenderingContext`).
//! 2. egui dessine la barre d'outils, puis colle l'image de la page en dessous.

use crate::langue::tr;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::donnees::Donnees;
use crate::pwa::AppInstallee;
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
    /// Ctrl+F : ouvrir la barre de recherche dans la page.
    OuvrirRecherche,
    /// Chercher ce texte dans la page (résultat suivant, ou précédent si `arriere`).
    Chercher { texte: String, arriere: bool },
    FermerRecherche,
    /// F11 : plein écran (ou sortie du plein écran d'une vidéo).
    BasculerPleinEcran,
    /// Ouvre le dossier Téléchargements.
    OuvrirTelechargements,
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
    /// Ajouter / retirer la page des favoris (Ctrl+D).
    BasculerFavori,
    SupprimerFavori(String),
    /// Ouvrir une adresse dans un nouvel onglet (clic molette sur un favori…).
    OuvrirDansNouvelOnglet(String),
    /// Afficher / cacher l'historique (Ctrl+H).
    BasculerHistorique,
    EffacerHistorique,
    /// Installer la page comme application web (PWA).
    InstallerPwa,
    /// Paramètres : afficher / cacher, moteur de recherche, onglets au démarrage.
    BasculerParametres,
    ChangerMoteur(String),
    ChangerRestauration(bool),
    /// Lire les vidéos YouTube avec le lecteur Osmium (mpv).
    ChangerLecteurVideo(bool),
    /// Langue de l'interface (None : celle du système).
    ChangerLangue(Option<String>),
    /// Afficher / cacher la liste des applications installées.
    BasculerApplications,
    OuvrirApplication(AppInstallee),
    DesinstallerApplication(String),
    /// Premier lancement guidé : importer les favoris d'un autre navigateur.
    ImporterFavoris(usize, crate::importer::Source),
    /// Faire d'Osmium Browser le navigateur par défaut du système.
    DefinirParDefaut,
    /// Premier lancement guidé terminé (ou passé).
    TerminerBienvenue,
    /// Paramètres › « Revoir le premier lancement ».
    RevoirBienvenue,
    /// Mode de secours graphique aux prochains lancements.
    ChangerSecours(bool),
    /// Paramètres › « Ce qui ne marche pas encore ».
    OuvrirLimites,
    /// Zoom de la page (Ctrl + / Ctrl − / Ctrl 0).
    ZoomPlus,
    ZoomMoins,
    ZoomNormal,
}

/// Longueur maximale du titre affiché dans un onglet.
const LONGUEUR_TITRE_ONGLET: usize = 24;

/// Texte affiché dans un onglet : le titre de la page, sinon le site, sinon « Nouvel onglet ».
fn titre_onglet(webview: &WebView) -> String {
    let titre = webview
        .page_title()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| webview.url().and_then(|u| u.host_str().map(str::to_string)))
        .unwrap_or_else(|| tr("Nouvel onglet").to_string());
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
    synchro_desactivee: bool,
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
    /// Fenêtre d'application web : pas d'onglets ni de barre d'adresse.
    mode_app: bool,
    /// La page de l'onglet actif est une application web installable.
    pub peut_installer: bool,
    /// Icônes des sites déjà chargées (par nom de domaine). `None` : pas d'icône sur le disque.
    favicons: HashMap<String, Option<(egui::TextureHandle, egui::load::SizedTexture)>>,
    /// Message affiché quelques secondes en haut de la page.
    message: Option<(String, std::time::Instant)>,
    /// Fenêtre des paramètres ouverte.
    parametres_ouvert: bool,
    /// Fenêtre des applications installées ouverte, et leur liste.
    applications_ouvert: bool,
    pub applications: Vec<AppInstallee>,
    /// Curseur demandé par la page (main sur les liens, texte…).
    pub curseur_page: egui::CursorIcon,
    /// Liste de suggestions affichée sous la barre d'adresse.
    suggestions_visibles: bool,
    /// Fenêtre de l'historique ouverte.
    historique_ouvert: bool,
    /// Texte tapé dans la recherche de l'historique.
    recherche_historique: String,
    /// Barre « Rechercher dans la page » (Ctrl+F), si elle est ouverte.
    pub recherche: Option<Recherche>,
    /// Plein écran : barres cachées.
    pub plein_ecran: bool,
    /// Premier lancement guidé, s'il est affiché.
    pub bienvenue: Option<Bienvenue>,
}

/// Premier lancement guidé : langue, moteur de recherche, favoris, navigateur par défaut.
pub struct Bienvenue {
    etape: usize,
    /// Autres navigateurs trouvés, et le résultat de leur import.
    sources: Vec<(crate::importer::Source, Option<String>)>,
    /// Osmium Browser est déjà le navigateur par défaut.
    pub par_defaut: bool,
    /// Résultat du bouton « Utiliser par défaut ».
    pub message_defaut: Option<String>,
}

const ETAPES_BIENVENUE: usize = 4;

impl Bienvenue {
    pub fn nouveau() -> Self {
        Self {
            etape: 0,
            sources: crate::importer::sources().into_iter().map(|s| (s, None)).collect(),
            par_defaut: est_navigateur_par_defaut(),
            message_defaut: None,
        }
    }

    pub fn resultat_import(&mut self, i: usize, texte: String) {
        if let Some((_, r)) = self.sources.get_mut(i) {
            *r = Some(texte);
        }
    }
}

/// Le système ouvre-t-il déjà les liens avec Osmium Browser ?
pub fn est_navigateur_par_defaut() -> bool {
    std::process::Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|s| String::from_utf8_lossy(&s.stdout).trim().starts_with("osmium-browser"))
}

/// Liste des langues (Paramètres et premier lancement).
fn choix_langue(ui: &mut egui::Ui, donnees: &Donnees, commandes: &mut Vec<Commande>, id: &str) {
    let auto = tr("Automatique (langue du système)");
    let nom_choisi = match donnees.langue.as_deref() {
        None => auto.clone(),
        Some(code) => crate::langue::LANGUES
            .iter()
            .find(|(c, _)| *c == code)
            .map_or(code.to_string(), |(_, n)| n.to_string()),
    };
    egui::ComboBox::from_id_salt(id)
        .selected_text(nom_choisi)
        .width(260.0)
        .show_ui(ui, |ui| {
            if ui.selectable_label(donnees.langue.is_none(), &auto).clicked()
                && donnees.langue.is_some()
            {
                commandes.push(Commande::ChangerLangue(None));
            }
            for (code, nom) in crate::langue::LANGUES {
                let choisi = donnees.langue.as_deref() == Some(*code);
                if ui.selectable_label(choisi, *nom).clicked() && !choisi {
                    commandes.push(Commande::ChangerLangue(Some(code.to_string())));
                }
            }
        });
}

/// Choix du moteur de recherche (Paramètres et premier lancement).
fn choix_moteur(ui: &mut egui::Ui, donnees: &Donnees, commandes: &mut Vec<Commande>) {
    ui.scope(|ui| {
        cases_visibles(ui);
        for (id, nom, _, _) in crate::donnees::MOTEURS {
            if ui.radio(donnees.moteur == *id, tr(nom)).clicked() && donnees.moteur != *id {
                commandes.push(Commande::ChangerMoteur(id.to_string()));
            }
        }
    });
}

/// Cercles de choix et cases à cocher bien visibles sur le fond sombre
/// (sans contour, ils se confondaient avec la fenêtre).
fn cases_visibles(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets;
    w.inactive.bg_stroke = egui::Stroke::new(1.5, OSMIUM_TEXTE_DOUX);
    w.inactive.bg_fill = OSMIUM_CHAMP;
    w.inactive.fg_stroke = egui::Stroke::new(2.0, OSMIUM_TEXTE);
}

/// Fenêtre du premier lancement guidé.
fn afficher_bienvenue(
    ctx: &egui::Context,
    b: &mut Bienvenue,
    donnees: &Donnees,
    commandes: &mut Vec<Commande>,
) {
    let doux = |t: String| egui::RichText::new(t).color(OSMIUM_TEXTE_DOUX);
    egui::Window::new(tr("Bienvenue"))
        .id(egui::Id::new("bienvenue"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(460.0, 300.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(doux(crate::langue::trf(
                "Étape {n} sur {total}",
                &[("n", &(b.etape + 1).to_string()), ("total", &ETAPES_BIENVENUE.to_string())],
            )));
            ui.add_space(4.0);
            match b.etape {
                0 => {
                    ui.heading(tr("Bienvenue dans Osmium Browser"));
                    ui.add_space(6.0);
                    ui.label(tr("Un navigateur rapide et respectueux de ta vie privée, basé sur le moteur européen Servo. Quelques réglages et c'est parti."));
                    ui.add_space(14.0);
                    ui.label(egui::RichText::new(tr("Langue")).strong());
                    choix_langue(ui, donnees, commandes, "langue_bienvenue");
                }
                1 => {
                    ui.heading(tr("Moteur de recherche"));
                    ui.add_space(6.0);
                    ui.label(tr("Il sert quand tu tapes autre chose qu'une adresse dans la barre du haut."));
                    ui.add_space(10.0);
                    choix_moteur(ui, donnees, commandes);
                }
                2 => {
                    ui.heading(tr("Importer tes favoris"));
                    ui.add_space(6.0);
                    if b.sources.is_empty() {
                        ui.label(tr("Aucun autre navigateur trouvé : rien à importer."));
                    } else {
                        ui.label(tr("Récupère les favoris d'un autre navigateur installé :"));
                        ui.add_space(8.0);
                        egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                            for (i, (source, resultat)) in b.sources.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(&source.nom).strong());
                                    match resultat {
                                        Some(r) => {
                                            ui.label(doux(r.clone()));
                                        }
                                        None => {
                                            if ui.button(tr("Importer")).clicked() {
                                                commandes.push(Commande::ImporterFavoris(i, source.clone()));
                                            }
                                        }
                                    }
                                });
                            }
                        });
                        ui.label(egui::RichText::new(tr("Firefox : ce sont les favoris de sa dernière sauvegarde automatique (faite chaque jour).")).small().color(OSMIUM_TEXTE_DOUX));
                    }
                }
                _ => {
                    ui.heading(tr("Navigateur par défaut"));
                    ui.add_space(6.0);
                    ui.label(tr("Les liens ouverts depuis tes autres applications s'ouvriront dans Osmium Browser."));
                    ui.add_space(10.0);
                    if b.par_defaut {
                        ui.label(egui::RichText::new(tr("✓ Osmium Browser est ton navigateur par défaut.")).strong());
                    } else if ui.button(tr("Utiliser Osmium Browser par défaut")).clicked() {
                        commandes.push(Commande::DefinirParDefaut);
                    }
                    if let Some(m) = &b.message_defaut {
                        ui.label(doux(m.clone()));
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(tr("Tu pourras changer tous ces choix dans ⚙ Paramètres.")).small().color(OSMIUM_TEXTE_DOUX));
                }
            }
            ui.add_space((ui.available_height() - 30.0).max(0.0));
            ui.separator();
            ui.horizontal(|ui| {
                let derniere = b.etape + 1 == ETAPES_BIENVENUE;
                if !derniere && ui.button(tr("Passer")).clicked() {
                    commandes.push(Commande::TerminerBienvenue);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let suivant = if derniere { tr("C'est parti") } else { tr("Suivant") };
                    if ui.button(egui::RichText::new(suivant).strong()).clicked() {
                        if derniere {
                            commandes.push(Commande::TerminerBienvenue);
                        } else {
                            b.etape += 1;
                        }
                    }
                    if b.etape > 0 && ui.button(tr("Précédent")).clicked() {
                        b.etape -= 1;
                    }
                });
            });
        });
}

/// Barre de recherche dans la page.
#[derive(Default)]
pub struct Recherche {
    pub texte: String,
    /// « 2/7 », « 0/0 »… renvoyé par la page.
    pub resultat: String,
    /// Donner le clavier au champ au prochain dessin.
    pub focus: bool,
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
        mode_app: bool,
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
        appliquer_police(&context.egui_ctx);

        Self {
            rendering_context,
            synchro_desactivee: false,
            recherche: None,
            plein_ecran: false,
            bienvenue: None,
            context,
            hauteur_barre: 0.0,
            adresse: adresse_initiale.to_string(),
            adresse_modifiee: false,
            focus_adresse_demande: false,
            selection_en_attente: false,
            page_a_le_focus: true,
            historique_ouvert: false,
            recherche_historique: String::new(),
            mode_app,
            peut_installer: false,
            message: None,
            favicons: HashMap::new(),
            applications_ouvert: false,
            parametres_ouvert: false,
            applications: Vec::new(),
            curseur_page: egui::CursorIcon::Default,
            suggestions_visibles: false,
        }
    }

    /// Ouvre ou ferme la fenêtre des paramètres.
    pub fn basculer_parametres(&mut self) {
        self.parametres_ouvert = !self.parametres_ouvert;
    }

    /// Ouvre ou ferme la fenêtre des applications installées.
    pub fn basculer_applications(&mut self) -> bool {
        self.applications_ouvert = !self.applications_ouvert;
        self.applications_ouvert
    }

    /// L'icône d'un site a changé : on la relira depuis le disque.
    pub fn oublier_favicon(&mut self, hote: &str) {
        self.favicons.remove(hote);
    }

    /// Affiche un message pendant quelques secondes.
    pub fn afficher_message(&mut self, message: String) {
        self.message = Some((message, std::time::Instant::now()));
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

    /// Ouvre ou ferme la fenêtre de l'historique (Ctrl+H).
    pub fn basculer_historique(&mut self) {
        self.historique_ouvert = !self.historique_ouvert;
    }

    /// La souris est-elle sur un élément de l'interface (barres, fenêtre de l'historique…) ?
    pub fn pointeur_sur_interface(&self) -> bool {
        self.context.egui_ctx.is_pointer_over_area()
    }

    /// Demande le focus sur la barre d'adresse (raccourci Ctrl+L).
    pub fn demander_focus_adresse(&mut self) {
        self.focus_adresse_demande = true;
        self.page_a_le_focus = false;
    }

    /// Construit l'interface pour cette image et renvoie les actions demandées.
    pub fn update(
        &mut self,
        window: &Window,
        onglets: &[WebView],
        actif: usize,
        donnees: &Donnees,
        dialogues: &mut Vec<crate::dialog::Dialog>,
        page_a_peindre: bool,
    ) -> Vec<Commande> {
        // La page n'est redessinée par Servo que si elle a changé : survoler un bouton ou
        // animer l'icône de chargement ne redessine que la barre d'outils (plus fluide).
        let mut peindre_page = page_a_peindre;
        self.rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");

        let mut commandes = Vec::new();
        let Some(webview) = onglets.get(actif) else {
            return commandes;
        };
        let titres: Vec<String> = onglets.iter().map(titre_onglet).collect();
        let hotes_onglets: Vec<Option<String>> = onglets
            .iter()
            .map(|w| w.url().and_then(|u| u.host_str().map(str::to_string)))
            .collect();
        let hotes_favoris: Vec<Option<String>> = donnees
            .favoris
            .iter()
            .map(|f| {
                url::Url::parse(&f.url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_string))
            })
            .collect();

        // Met à jour l'adresse affichée, sauf si l'utilisateur est en train de la modifier.
        if !self.adresse_modifiee {
            if let Some(url) = webview.url().map(crate::donnees::sans_identifiants) {
                // Page « Nouvel onglet » : barre d'adresse vide, prête pour la saisie.
                self.adresse = if crate::accueil::est_accueil(&url) {
                    String::new()
                } else {
                    url.to_string()
                };
            }
        }
        let peut_reculer = webview.can_go_back();
        let peut_avancer = webview.can_go_forward();
        let url_actuelle = webview
            .url()
            .map(|u| crate::donnees::sans_identifiants(u).to_string()).unwrap_or_default();
        let est_favori = donnees.est_favori(&url_actuelle);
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
            historique_ouvert,
            recherche_historique,
            mode_app,
            peut_installer,
            message,
            favicons,
            applications_ouvert,
            parametres_ouvert,
            applications,
            curseur_page,
            suggestions_visibles,
            synchro_desactivee: _,
            recherche,
            plein_ecran,
            bienvenue,
        } = self;

        context.run(window, |ctx| {
            let egui_ctx = ctx.ctx().clone();
            let mut icone_de = |hote: &Option<String>| {
                hote.as_deref()
                    .and_then(|h| favicon_pour(favicons, &egui_ctx, h))
            };
            let icones_onglets: Vec<_> = hotes_onglets.iter().map(&mut icone_de).collect();
            let icones_favoris: Vec<_> = hotes_favoris.iter().map(&mut icone_de).collect();

            if *mode_app || *plein_ecran {
                *hauteur_barre = 0.0;
            } else {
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
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (index, titre) in titres.iter().enumerate() {
                                        if let Some(icone) = icones_onglets[index] {
                                            ui.add(
                                                egui::Image::from_texture(icone)
                                                    .fit_to_exact_size(Vec2 { x: 16.0, y: 16.0 }),
                                            );
                                        }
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
                                        if bouton_icone(ui, Icone::Fermer, true, None)
                                            .on_hover_text(tr("Fermer l'onglet (Ctrl+W)"))
                                            .clicked()
                                        {
                                            commandes.push(Commande::Fermer(index));
                                        }
                                        ui.separator();
                                    }
                                    if bouton_icone(ui, Icone::Plus, true, None)
                                        .on_hover_text(tr("Nouvel onglet (Ctrl+T)"))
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
                                if bouton_icone(ui, Icone::Precedent, peut_reculer, None)
                                    .on_hover_text(tr("Précédent (Alt+←)"))
                                    .clicked()
                                {
                                    *adresse_modifiee = false;
                                    commandes.push(Commande::Precedent);
                                }
                                if bouton_icone(ui, Icone::Suivant, peut_avancer, None)
                                    .on_hover_text(tr("Suivant (Alt+→)"))
                                    .clicked()
                                {
                                    *adresse_modifiee = false;
                                    commandes.push(Commande::Suivant);
                                }
                                let icone_recharger = if en_chargement {
                                    Icone::Chargement
                                } else {
                                    Icone::Recharger
                                };
                                if bouton_icone(ui, icone_recharger, true, None)
                                    .on_hover_text(tr("Recharger (F5)"))
                                    .clicked()
                                {
                                    *adresse_modifiee = false;
                                    commandes.push(Commande::Recharger);
                                }
                                ui.add_space(4.0);

                                let id_adresse = egui::Id::new("barre_adresse");
                                // Place pour les boutons ★ et historique à droite de la barre.
                                let place_installer = if *peut_installer { 150.0 } else { 0.0 };
                                let largeur_champ =
                                    (ui.available_width() - 4.0 * 40.0 - place_installer)
                                        .max(100.0);
                                let champ = ui.add_sized(
                                    Vec2 {
                                        x: largeur_champ,
                                        y: ui.available_height(),
                                    },
                                    egui::TextEdit::singleline(adresse)
                                        .id(id_adresse)
                                        .hint_text(tr("Rechercher ou saisir une adresse"))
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
                                    if let Some(mut etat) =
                                        TextEditState::load(ui.ctx(), id_adresse)
                                    {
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
                                // Suggestions (favoris + historique) pendant la saisie
                                if champ.has_focus() && *adresse_modifiee {
                                    *suggestions_visibles = !adresse.trim().is_empty();
                                }
                                if !*adresse_modifiee {
                                    *suggestions_visibles = false;
                                }
                                if *suggestions_visibles {
                                    match afficher_suggestions(
                                        ui.ctx(),
                                        champ.rect,
                                        adresse,
                                        donnees,
                                    ) {
                                        Suggestion::Choisie(url) => {
                                            *suggestions_visibles = false;
                                            *adresse_modifiee = false;
                                            *page_a_le_focus = true;
                                            commandes.push(Commande::Aller(url));
                                        }
                                        Suggestion::Fermer => *suggestions_visibles = false,
                                        Suggestion::Rien => {}
                                    }
                                }

                                if champ.lost_focus() {
                                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                                        *suggestions_visibles = false;
                                        *adresse_modifiee = false;
                                        commandes.push(Commande::Aller(adresse.clone()));
                                        *page_a_le_focus = true;
                                    } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                                        // Échap : annule la saisie.
                                        *suggestions_visibles = false;
                                        *adresse_modifiee = false;
                                        *page_a_le_focus = true;
                                    }
                                }

                                // Bouton « Installer » quand la page est une application web
                                if *peut_installer {
                                    let installer = egui::Button::new(
                                        egui::RichText::new(tr("Installer l'appli"))
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(OSMIUM_BLEU)
                                    .min_size(Vec2 { x: 140.0, y: 30.0 });
                                    if ui
                                        .add(installer)
                                        .on_hover_text(
                                            "Installer ce site comme une application : \
                                         il aura sa propre fenêtre et son icône dans le menu",
                                        )
                                        .clicked()
                                    {
                                        commandes.push(Commande::InstallerPwa);
                                    }
                                }

                                // ★ : ajouter / retirer des favoris
                                let (icone_etoile, couleur_etoile) = if est_favori {
                                    (
                                        Icone::EtoilePleine,
                                        Some(egui::Color32::from_rgb(0xff, 0xc8, 0x3d)),
                                    )
                                } else {
                                    (Icone::Etoile, None)
                                };
                                let aide = if est_favori {
                                    tr("Retirer des favoris (Ctrl+D)")
                                } else {
                                    tr("Ajouter aux favoris (Ctrl+D)")
                                };
                                if bouton_icone(ui, icone_etoile, true, couleur_etoile)
                                    .on_hover_text(aide)
                                    .clicked()
                                {
                                    commandes.push(Commande::BasculerFavori);
                                }
                                if bouton_icone(ui, Icone::Historique, true, None)
                                    .on_hover_text(tr("Historique (Ctrl+H)"))
                                    .clicked()
                                {
                                    commandes.push(Commande::BasculerHistorique);
                                }
                                if bouton_icone(ui, Icone::Applications, true, None)
                                    .on_hover_text(tr("Applications installées"))
                                    .clicked()
                                {
                                    commandes.push(Commande::BasculerApplications);
                                }
                                if bouton_icone(ui, Icone::Parametres, true, None)
                                    .on_hover_text(tr("Paramètres"))
                                    .clicked()
                                {
                                    commandes.push(Commande::BasculerParametres);
                                }
                            },
                        );
                    });

                // Barre des favoris (affichée seulement s'il y en a)
                let mut bas_des_barres = barre.response.rect.max.y;
                if !donnees.favoris.is_empty() {
                    let cadre_favoris =
                        egui::Frame::default()
                            .fill(OSMIUM_FOND)
                            .inner_margin(egui::Margin {
                                left: 8,
                                right: 8,
                                top: 0,
                                bottom: 4,
                            });
                    let barre_favoris =
                        Panel::top("favoris")
                            .frame(cadre_favoris)
                            .show_inside(ctx, |ui| {
                                egui::ScrollArea::horizontal()
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            for (index, favori) in
                                                donnees.favoris.iter().enumerate()
                                            {
                                                if let Some(icone) = icones_favoris[index] {
                                                    ui.add(
                                                        egui::Image::from_texture(icone)
                                                            .fit_to_exact_size(Vec2 {
                                                                x: 14.0,
                                                                y: 14.0,
                                                            }),
                                                    );
                                                }
                                                let texte = raccourcir(&favori.titre, 20);
                                                let reponse = ui
                                                    .add(egui::Button::new(texte).frame(false))
                                                    .on_hover_text(favori.url.as_str());
                                                if reponse.clicked() {
                                                    commandes
                                                        .push(Commande::Aller(favori.url.clone()));
                                                }
                                                if reponse.middle_clicked() {
                                                    commandes.push(
                                                        Commande::OuvrirDansNouvelOnglet(
                                                            favori.url.clone(),
                                                        ),
                                                    );
                                                }
                                                reponse.context_menu(|ui| {
                                                    if ui
                                                        .button(tr("Ouvrir dans un nouvel onglet"))
                                                        .clicked()
                                                    {
                                                        commandes.push(
                                                            Commande::OuvrirDansNouvelOnglet(
                                                                favori.url.clone(),
                                                            ),
                                                        );
                                                        ui.close();
                                                    }
                                                    if ui.button(tr("Supprimer le favori")).clicked() {
                                                        commandes.push(Commande::SupprimerFavori(
                                                            favori.url.clone(),
                                                        ));
                                                        ui.close();
                                                    }
                                                });
                                            }
                                        });
                                    });
                            });
                    bas_des_barres = barre_favoris.response.rect.max.y;
                }

                // Barre « Rechercher dans la page » (Ctrl+F)
                if let Some(r) = recherche.as_mut() {
                    let cadre = egui::Frame::default()
                        .fill(OSMIUM_FOND)
                        .inner_margin(egui::Margin { left: 8, right: 8, top: 2, bottom: 6 });
                    let barre_recherche = Panel::top("recherche").frame(cadre).show_inside(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(tr("Rechercher dans la page")).color(OSMIUM_TEXTE_DOUX));
                            let champ = ui.add(
                                egui::TextEdit::singleline(&mut r.texte)
                                    .desired_width(260.0)
                                    .hint_text(tr("texte à trouver")),
                            );
                            if r.focus {
                                champ.request_focus();
                                r.focus = false;
                            }
                            let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let echap = ui.input(|i| i.key_pressed(egui::Key::Escape));
                            let maj = ui.input(|i| i.modifiers.shift);
                            if champ.changed() {
                                commandes.push(Commande::Chercher { texte: r.texte.clone(), arriere: false });
                            }
                            if entree {
                                commandes.push(Commande::Chercher { texte: r.texte.clone(), arriere: maj });
                                r.focus = true;
                            }
                            if ui.button(tr("Précédent")).on_hover_text(tr("Maj+Entrée")).clicked() {
                                commandes.push(Commande::Chercher { texte: r.texte.clone(), arriere: true });
                            }
                            if ui.button(tr("Suivant")).on_hover_text(tr("Entrée")).clicked() {
                                commandes.push(Commande::Chercher { texte: r.texte.clone(), arriere: false });
                            }
                            let resultat = match r.resultat.as_str() {
                                "" => String::new(),
                                "0/0" => tr("aucun résultat").to_string(),
                                autre => autre.to_string(),
                            };
                            ui.label(egui::RichText::new(resultat).color(OSMIUM_TEXTE_DOUX));
                            if ui.button(tr("Fermer")).clicked() || (echap && (champ.has_focus() || champ.lost_focus())) {
                                commandes.push(Commande::FermerRecherche);
                            }
                        });
                    });
                    bas_des_barres = barre_recherche.response.rect.max.y;
                }
                *hauteur_barre = bas_des_barres;

                // Fenêtre des paramètres
                if *parametres_ouvert {
                    let mut ouvert = true;
                    egui::Window::new(tr("Paramètres"))
                        .open(&mut ouvert)
                        .collapsible(false)
                        .resizable(false)
                        .default_width(380.0)
                        .anchor(
                            egui::Align2::RIGHT_TOP,
                            Vec2 {
                                x: -12.0,
                                y: bas_des_barres + 8.0,
                            },
                        )
                        .show(&ctx.ctx().clone(), |ui| {
                            cases_visibles(ui);
                            ui.label(egui::RichText::new(tr("Langue")).strong());
                            choix_langue(ui, donnees, &mut commandes, "langue");
                            ui.label(
                                egui::RichText::new(tr("Les sites web suivront ce choix au prochain démarrage."))
                                    .small()
                                    .color(OSMIUM_TEXTE_DOUX),
                            );
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new(tr("Moteur de recherche")).strong());
                            choix_moteur(ui, donnees, &mut commandes);
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new(tr("Vidéos YouTube")).strong());
                            let mut lecteur = donnees.lecteur_video;
                            if ui
                                .checkbox(&mut lecteur, tr("Les lire avec le lecteur Osmium (mpv)"))
                                .changed()
                            {
                                commandes.push(Commande::ChangerLecteurVideo(lecteur));
                            }
                            ui.label(
                                egui::RichText::new(
                                    tr("Servo ne sait pas encore lire les vidéos YouTube : elles s'ouvrent dans mpv."),
                                )
                                .small()
                                .color(OSMIUM_TEXTE_DOUX),
                            );
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new(tr("Au démarrage")).strong());
                            let mut restaurer = donnees.restaurer_onglets;
                            if ui
                                .checkbox(&mut restaurer, tr("Rouvrir les onglets de la dernière fois"))
                                .changed()
                            {
                                commandes.push(Commande::ChangerRestauration(restaurer));
                            }
                            ui.label(
                                egui::RichText::new(
                                    tr("Sinon, le navigateur s'ouvre sur la page « Nouvel onglet »."),
                                )
                                .small()
                                .color(OSMIUM_TEXTE_DOUX),
                            );
                            ui.add_space(12.0);
                            ui.label(egui::RichText::new(tr("Affichage")).strong());
                            let mut secours = crate::secours::enregistre();
                            ui.scope(|ui| {
                                cases_visibles(ui);
                                if ui
                                    .checkbox(&mut secours, tr("Mode de secours graphique (sans la carte graphique)"))
                                    .changed()
                                {
                                    commandes.push(Commande::ChangerSecours(secours));
                                }
                            });
                            ui.label(
                                egui::RichText::new(if crate::secours::actif() {
                                    tr("Actif en ce moment. Plus lent : à garder seulement si le navigateur plante sans lui. Pris en compte au prochain démarrage.")
                                } else {
                                    tr("À cocher seulement si le navigateur plante ou s'affiche mal. Pris en compte au prochain démarrage.")
                                })
                                .small()
                                .color(OSMIUM_TEXTE_DOUX),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button(tr("Revoir le premier lancement")).clicked() {
                                    commandes.push(Commande::RevoirBienvenue);
                                }
                                if ui.button(tr("Ce qui ne marche pas encore")).clicked() {
                                    commandes.push(Commande::OuvrirLimites);
                                }
                            });
                            ui.add_space(12.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Osmium Browser{} {} ({} {}) — {}",
                                    if cfg!(feature = "plus") { "+" } else { "" },
                                    env!("CARGO_PKG_VERSION"),
                                    tr("compilation"),
                                    option_env!("GITHUB_SHA")
                                        .map(|sha| &sha[..7.min(sha.len())])
                                        .unwrap_or("locale"),
                                    tr("moteur Servo"),
                                ))
                                .small()
                                .color(OSMIUM_TEXTE_DOUX),
                            );
                        });
                    if !ouvert {
                        *parametres_ouvert = false;
                    }
                }

                // Premier lancement guidé
                if let Some(b) = bienvenue.as_mut() {
                    afficher_bienvenue(&ctx.ctx().clone(), b, donnees, &mut commandes);
                }

                // Fenêtre des applications installées
                if *applications_ouvert {
                    let mut ouvert = true;
                    egui::Window::new(tr("Applications installées"))
                        .open(&mut ouvert)
                        .collapsible(false)
                        .resizable(true)
                        .default_size(Vec2 { x: 460.0, y: 420.0 })
                        .anchor(
                            egui::Align2::RIGHT_TOP,
                            Vec2 {
                                x: -12.0,
                                y: bas_des_barres + 8.0,
                            },
                        )
                        .show(&ctx.ctx().clone(), |ui| {
                            if applications.is_empty() {
                                ui.label(
                                    tr("Aucune application installée.\n\nSur un site comme excalidraw.com, clique sur « Installer l'appli »."),
                                );
                            }
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                for app in applications.iter() {
                                    ui.horizontal(|ui| {
                                        let icone = app.icone.as_ref().and_then(|chemin| {
                                            let cle = format!("app:{}", chemin.display());
                                            texture_fichier(favicons, ui.ctx(), &cle, chemin)
                                        });
                                        match icone {
                                            Some(icone) => {
                                                ui.add(
                                                    egui::Image::from_texture(icone)
                                                        .fit_to_exact_size(Vec2 {
                                                            x: 32.0,
                                                            y: 32.0,
                                                        }),
                                                );
                                            }
                                            None => {
                                                ui.allocate_exact_size(
                                                    Vec2 { x: 32.0, y: 32.0 },
                                                    egui::Sense::hover(),
                                                );
                                            }
                                        }
                                        ui.vertical(|ui| {
                                            ui.label(
                                                egui::RichText::new(app.nom.as_str()).strong(),
                                            );
                                            ui.label(
                                                egui::RichText::new(
                                                    app.url.host_str().unwrap_or(""),
                                                )
                                                .small()
                                                .color(OSMIUM_TEXTE_DOUX),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui.button(tr("Désinstaller")).clicked() {
                                                    commandes.push(
                                                        Commande::DesinstallerApplication(
                                                            app.id.clone(),
                                                        ),
                                                    );
                                                }
                                                if ui.button(tr("Ouvrir")).clicked() {
                                                    commandes.push(Commande::OuvrirApplication(
                                                        app.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                }
                            });
                        });
                    if !ouvert {
                        *applications_ouvert = false;
                    }
                }

                // Fenêtre de l'historique
                if *historique_ouvert {
                    let mut ouvert = true;
                    egui::Window::new(tr("Historique"))
                        .open(&mut ouvert)
                        .collapsible(false)
                        .resizable(true)
                        .default_size(Vec2 { x: 460.0, y: 560.0 })
                        .anchor(
                            egui::Align2::RIGHT_TOP,
                            Vec2 {
                                x: -12.0,
                                y: bas_des_barres + 8.0,
                            },
                        )
                        .show(&ctx.ctx().clone(), |ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(recherche_historique)
                                        .hint_text(tr("Rechercher dans l'historique"))
                                        .desired_width(300.0),
                                );
                                if ui.button(tr("Tout effacer")).clicked() {
                                    commandes.push(Commande::EffacerHistorique);
                                }
                            });
                            ui.separator();
                            let filtre = recherche_historique.to_lowercase();
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                let mut affichees = 0;
                                for visite in donnees.historique.iter().rev() {
                                    if !filtre.is_empty()
                                        && !visite.titre.to_lowercase().contains(&filtre)
                                        && !visite.url.to_lowercase().contains(&filtre)
                                    {
                                        continue;
                                    }
                                    let titre = if visite.titre.trim().is_empty() {
                                        visite.url.as_str()
                                    } else {
                                        visite.titre.as_str()
                                    };
                                    let reponse = ui
                                        .add(
                                            egui::Button::new(raccourcir(titre, 60))
                                                .frame(false)
                                                .wrap_mode(egui::TextWrapMode::Truncate),
                                        )
                                        .on_hover_text(visite.url.as_str());
                                    if reponse.clicked() {
                                        commandes.push(Commande::Aller(visite.url.clone()));
                                    }
                                    if reponse.middle_clicked() {
                                        commandes.push(Commande::OuvrirDansNouvelOnglet(
                                            visite.url.clone(),
                                        ));
                                    }
                                    affichees += 1;
                                    if affichees >= 300 {
                                        break;
                                    }
                                }
                                if affichees == 0 {
                                    ui.label(tr("Aucune page."));
                                }
                            });
                        });
                    if !ouvert {
                        *historique_ouvert = false;
                    }
                }
            }

            // Message temporaire (installation d'une application…)
            if message
                .as_ref()
                .is_some_and(|(_, debut)| debut.elapsed().as_secs() >= 6)
            {
                *message = None;
            }
            if let Some((texte, _)) = message.as_ref() {
                egui::Area::new(egui::Id::new("message"))
                    .anchor(
                        egui::Align2::CENTER_TOP,
                        Vec2 {
                            x: 0.0,
                            y: *hauteur_barre + 12.0,
                        },
                    )
                    .show(&ctx.ctx().clone(), |ui| {
                        egui::Frame::default()
                            .fill(OSMIUM_ACTIF)
                            .stroke(egui::Stroke::new(1.0, OSMIUM_VIOLET))
                            .corner_radius(12u8)
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(texte.as_str());
                            });
                    });
                ctx.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            }

            // Le reste de la fenêtre est pour la page web.
            let zone_page = ctx.available_rect_before_wrap();
            // Curseur de la page (main sur les liens…) quand la souris est sur la page.
            let ctx_curseur = ctx.ctx().clone();
            let sur_page = ctx_curseur
                .pointer_hover_pos()
                .is_some_and(|p| zone_page.contains(p))
                && !ctx_curseur.is_pointer_over_area();
            // Fenêtres demandées par la page (menu clic droit, <select>, alert…)
            if !dialogues.is_empty() {
                dialogues.retain_mut(|d| d.update(&ctx_curseur, zone_page));
            }
            if sur_page && dialogues.is_empty() {
                ctx_curseur.set_cursor_icon(*curseur_page);
            }
            let echelle = ctx.pixels_per_point();
            let largeur = (zone_page.width() * echelle).round();
            let hauteur = (zone_page.height() * echelle).round();
            let actuelle = webview.size();
            if (largeur != actuelle.width || hauteur != actuelle.height)
                && largeur >= 1.0
                && hauteur >= 1.0
            {
                webview.resize(PhysicalSize::new(largeur as u32, hauteur as u32));
                peindre_page = true;
            }

            // Servo dessine la page dans son image hors écran (seulement si elle a changé)…
            if peindre_page {
                let _ = rendering_context.make_current();
                webview.paint();
                rendering_context.present();
            }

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

        // Si un champ de l'interface a le clavier (barre d'adresse, recherche de
        // l'historique…), les touches ne doivent pas aller à la page.
        if self.context.egui_ctx.wants_keyboard_input() {
            self.page_a_le_focus = false;
        }
        if self.context.egui_ctx.has_requested_repaint() {
            window.request_redraw();
        }
        commandes
    }

    /// Affiche à l'écran ce qui a été construit par `update`.
    /// Recharge les polices de l'interface (changement de langue : chinois, japonais, coréen…).
    pub fn appliquer_police(&self) {
        appliquer_police(&self.context.egui_ctx);
    }

    pub fn paint(&mut self, window: &Window) {
        self.rendering_context
            .make_current()
            .expect("Impossible d'activer le contexte de rendu");
        if !self.synchro_desactivee {
            // Par défaut, l'affichage attend que le compositeur (Hyprland) soit prêt avant de
            // rendre la main. Fenêtre cachée (autre espace de travail) : Hyprland ne répond plus,
            // le navigateur restait bloqué et était signalé « ne répond pas ». On n'attend plus :
            // c'est winit (pre_present_notify) qui cale les images sur l'écran.
            desactiver_attente_ecran();
            self.synchro_desactivee = true;
        }
        self.rendering_context
            .parent_context()
            .prepare_for_rendering();
        self.context.paint(window);
        window.pre_present_notify();
        self.rendering_context.parent_context().present();
    }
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

/// Icône d'un site : chargée depuis le disque la première fois, puis gardée en mémoire.
fn favicon_pour(
    cache: &mut HashMap<String, Option<(egui::TextureHandle, egui::load::SizedTexture)>>,
    ctx: &egui::Context,
    hote: &str,
) -> Option<egui::load::SizedTexture> {
    texture_fichier(cache, ctx, hote, &crate::accueil::chemin_favicon(hote))
}

/// Image du disque chargée en texture, gardée en mémoire sous la clé `cle`.
fn texture_fichier(
    cache: &mut HashMap<String, Option<(egui::TextureHandle, egui::load::SizedTexture)>>,
    ctx: &egui::Context,
    cle: &str,
    chemin: &std::path::Path,
) -> Option<egui::load::SizedTexture> {
    if !cache.contains_key(cle) {
        let texture = image::open(chemin).ok().map(|image| {
            let rgba = image.to_rgba8();
            let taille = [rgba.width() as usize, rgba.height() as usize];
            let couleurs = egui::ColorImage::from_rgba_unmultiplied(taille, rgba.as_raw());
            let poignee = ctx.load_texture(format!("image-{cle}"), couleurs, Default::default());
            let texture = egui::load::SizedTexture::new(
                poignee.id(),
                Vec2 {
                    x: taille[0] as f32,
                    y: taille[1] as f32,
                },
            );
            (poignee, texture)
        });
        cache.insert(cle.to_string(), texture);
    }
    cache.get(cle)?.as_ref().map(|(_, texture)| *texture)
}

/// Icônes de l'interface, dessinées en vectoriel (nettes à toutes les tailles).
#[derive(Clone, Copy)]
enum Icone {
    Precedent,
    Suivant,
    Recharger,
    Chargement,
    Etoile,
    EtoilePleine,
    Historique,
    Plus,
    Fermer,
    Applications,
    Parametres,
}

/// Bouton carré avec une icône vectorielle. `couleur` remplace la couleur du texte.
fn bouton_icone(
    ui: &mut egui::Ui,
    icone: Icone,
    actif: bool,
    couleur: Option<egui::Color32>,
) -> egui::Response {
    let taille = match icone {
        Icone::Fermer => Vec2 { x: 22.0, y: 22.0 },
        _ => Vec2 { x: 32.0, y: 32.0 },
    };
    let sens = if actif {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, reponse) = ui.allocate_exact_size(taille, sens);
    if !ui.is_rect_visible(rect) {
        return reponse;
    }
    let peintre = ui.painter();
    if actif && reponse.hovered() {
        let fond = if reponse.is_pointer_button_down_on() {
            OSMIUM_ACTIF
        } else {
            OSMIUM_SURVOL
        };
        peintre.rect_filled(rect, egui::CornerRadius::same(8), fond);
    }
    let couleur = if !actif {
        OSMIUM_TEXTE_DOUX.gamma_multiply(0.45)
    } else {
        couleur.unwrap_or(if reponse.hovered() {
            egui::Color32::WHITE
        } else {
            OSMIUM_TEXTE
        })
    };
    let trait_ = egui::Stroke::new(2.0, couleur);
    let c = rect.center();
    let p = |x: f32, y: f32| egui::pos2(c.x + x, c.y + y);

    match icone {
        Icone::Precedent => {
            peintre.line(vec![p(3.5, -7.0), p(-3.5, 0.0), p(3.5, 7.0)], trait_);
        }
        Icone::Suivant => {
            peintre.line(vec![p(-3.5, -7.0), p(3.5, 0.0), p(-3.5, 7.0)], trait_);
        }
        Icone::Recharger => {
            // Arc de cercle de 300° terminé par une pointe de flèche
            let r = 7.0;
            let debut = -60f32.to_radians();
            let points: Vec<egui::Pos2> = (0..=24)
                .map(|i| {
                    let a = debut + (i as f32 / 24.0) * 300f32.to_radians();
                    p(r * a.cos(), r * a.sin())
                })
                .collect();
            peintre.line(points, trait_);
            let bout = p(r * debut.cos(), r * debut.sin());
            peintre.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(bout.x - 4.5, bout.y - 1.5),
                    egui::pos2(bout.x + 2.5, bout.y - 3.5),
                    egui::pos2(bout.x + 0.5, bout.y + 3.5),
                ],
                couleur,
                egui::Stroke::NONE,
            ));
        }
        Icone::Chargement => {
            // Arc qui tourne pendant le chargement
            let temps = ui.input(|i| i.time) as f32;
            let r = 7.0;
            let debut = temps * 6.0;
            let points: Vec<egui::Pos2> = (0..=16)
                .map(|i| {
                    let a = debut + (i as f32 / 16.0) * 240f32.to_radians();
                    p(r * a.cos(), r * a.sin())
                })
                .collect();
            peintre.line(points, egui::Stroke::new(2.0, OSMIUM_VIOLET));
            ui.ctx().request_repaint();
        }
        Icone::Etoile | Icone::EtoilePleine => {
            let points: Vec<egui::Pos2> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { 8.5 } else { 3.6 };
                    let a = (-90.0 + i as f32 * 36.0).to_radians();
                    p(r * a.cos(), r * a.sin() + 0.5)
                })
                .collect();
            if matches!(icone, Icone::EtoilePleine) {
                // Étoile concave : on la remplit en triangles depuis le centre.
                for i in 0..10 {
                    peintre.add(egui::Shape::convex_polygon(
                        vec![p(0.0, 0.5), points[i], points[(i + 1) % 10]],
                        couleur,
                        egui::Stroke::NONE,
                    ));
                }
            } else {
                peintre.add(egui::Shape::closed_line(
                    points,
                    egui::Stroke::new(1.6, couleur),
                ));
            }
        }
        Icone::Historique => {
            peintre.circle_stroke(c, 8.0, egui::Stroke::new(1.8, couleur));
            peintre.line(
                vec![p(0.0, -4.5), p(0.0, 0.0), p(3.5, 2.5)],
                egui::Stroke::new(1.8, couleur),
            );
        }
        Icone::Applications => {
            // Grille de 4 carrés arrondis
            for (x, y) in [(-4.5, -4.5), (4.5, -4.5), (-4.5, 4.5), (4.5, 4.5)] {
                peintre.rect_stroke(
                    egui::Rect::from_center_size(p(x, y), Vec2 { x: 6.5, y: 6.5 }),
                    egui::CornerRadius::same(2),
                    egui::Stroke::new(1.6, couleur),
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icone::Parametres => {
            // Roue dentée : 8 dents autour d'un anneau
            let t = egui::Stroke::new(1.8, couleur);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::TAU / 8.0;
                peintre.line_segment(
                    [
                        p(5.5 * a.cos(), 5.5 * a.sin()),
                        p(8.5 * a.cos(), 8.5 * a.sin()),
                    ],
                    egui::Stroke::new(2.6, couleur),
                );
            }
            peintre.circle_stroke(c, 5.5, t);
            peintre.circle_stroke(c, 2.0, t);
        }
        Icone::Plus => {
            peintre.line_segment([p(-6.0, 0.0), p(6.0, 0.0)], trait_);
            peintre.line_segment([p(0.0, -6.0), p(0.0, 6.0)], trait_);
        }
        Icone::Fermer => {
            let t = egui::Stroke::new(1.6, couleur);
            peintre.line_segment([p(-4.0, -4.0), p(4.0, 4.0)], t);
            peintre.line_segment([p(4.0, -4.0), p(-4.0, 4.0)], t);
        }
    }
    reponse
}

/// Coupe un texte trop long et ajoute « … ».
fn raccourcir(texte: &str, max: usize) -> String {
    let texte = texte.trim();
    if texte.chars().count() > max {
        let court: String = texte.chars().take(max - 1).collect();
        format!("{court}…")
    } else {
        texte.to_string()
    }
}

/// Résultat de la liste de suggestions.
enum Suggestion {
    Rien,
    Fermer,
    Choisie(String),
}

/// Liste de suggestions sous la barre d'adresse : favoris puis historique récent.
fn afficher_suggestions(
    ctx: &egui::Context,
    champ: egui::Rect,
    saisie: &str,
    donnees: &Donnees,
) -> Suggestion {
    let filtre = saisie.trim().to_lowercase();
    let mut vues = std::collections::HashSet::new();
    let mut liste: Vec<(bool, &str, &str)> = Vec::new();
    let correspond = |titre: &str, url: &str| {
        titre.to_lowercase().contains(&filtre) || url.to_lowercase().contains(&filtre)
    };
    for favori in &donnees.favoris {
        if correspond(&favori.titre, &favori.url) && vues.insert(favori.url.as_str()) {
            liste.push((true, favori.titre.as_str(), favori.url.as_str()));
        }
    }
    for visite in donnees.historique.iter().rev() {
        if liste.len() >= 7 {
            break;
        }
        if correspond(&visite.titre, &visite.url) && vues.insert(visite.url.as_str()) {
            liste.push((false, visite.titre.as_str(), visite.url.as_str()));
        }
    }
    liste.truncate(7);
    if liste.is_empty() {
        return Suggestion::Rien;
    }

    let mut resultat = Suggestion::Rien;
    let zone = egui::Area::new(egui::Id::new("suggestions"))
        .order(egui::Order::Foreground)
        .fixed_pos(champ.left_bottom() + Vec2 { x: 0.0, y: 4.0 })
        .show(ctx, |ui| {
            egui::Frame::default()
                .fill(OSMIUM_FOND)
                .stroke(egui::Stroke::new(1.0, OSMIUM_ACTIF))
                .corner_radius(12u8)
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(champ.width() - 12.0);
                    for (favori, titre, url) in liste {
                        let etiquette = if titre.trim().is_empty() { url } else { titre };
                        let texte = format!(
                            "{}{}   —   {}",
                            if favori { "★ " } else { "" },
                            raccourcir(etiquette, 60),
                            raccourcir(url, 70)
                        );
                        let reponse = ui.add(
                            egui::Button::new(texte)
                                .frame(false)
                                .wrap_mode(egui::TextWrapMode::Truncate)
                                .min_size(Vec2 {
                                    x: champ.width() - 12.0,
                                    y: 28.0,
                                }),
                        );
                        if reponse.clicked() {
                            resultat = Suggestion::Choisie(url.to_string());
                        }
                    }
                });
        });
    // Un clic ailleurs (hors de la liste et de la barre d'adresse) ferme la liste.
    let clic_ailleurs = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| !zone.response.rect.contains(p) && !champ.contains(p))
    });
    if clic_ailleurs && matches!(resultat, Suggestion::Rien) {
        resultat = Suggestion::Fermer;
    }
    resultat
}

/// Désactive l'attente de l'écran (« vsync ») pour la surface EGL en cours.
/// Équivaut à `eglSwapInterval(display, 0)` ; libEGL est déjà chargée par Servo.
fn desactiver_attente_ecran() {
    use std::ffi::{c_char, c_int, c_void};
    unsafe extern "C" {
        fn dlopen(fichier: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(bib: *mut c_void, nom: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;
    unsafe {
        let bib = dlopen(c"libEGL.so.1".as_ptr(), RTLD_NOW);
        if bib.is_null() {
            tracing::warn!("libEGL introuvable : attente de l'écran conservée");
            return;
        }
        let ecran = dlsym(bib, c"eglGetCurrentDisplay".as_ptr());
        let intervalle = dlsym(bib, c"eglSwapInterval".as_ptr());
        if ecran.is_null() || intervalle.is_null() {
            return;
        }
        let ecran: extern "C" fn() -> *mut c_void = std::mem::transmute(ecran);
        let intervalle: extern "C" fn(*mut c_void, c_int) -> u32 = std::mem::transmute(intervalle);
        let affichage = ecran();
        if !affichage.is_null() && intervalle(affichage, 0) == 0 {
            tracing::warn!("eglSwapInterval(0) refusé");
        }
    }
}

/// Polices de l'interface : celles d'egui, plus Noto Sans CJK quand la langue l'exige
/// (sans elle, le chinois, le japonais et le coréen s'afficheraient en carrés).
fn appliquer_police(ctx: &egui::Context) {
    let mut polices = egui::FontDefinitions::default();
    if let Some((chemin, index)) = crate::langue::police_necessaire(&crate::langue::actuelle()) {
        match std::fs::read(&chemin) {
            Ok(octets) => {
                let mut donnees = egui::FontData::from_owned(octets);
                donnees.index = index;
                polices.font_data.insert("cjk".to_owned(), std::sync::Arc::new(donnees));
                for famille in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    polices.families.entry(famille).or_default().push("cjk".to_owned());
                }
            }
            Err(e) => tracing::warn!("police {} illisible : {e}", chemin.display()),
        }
    }
    ctx.set_fonts(polices);
}
