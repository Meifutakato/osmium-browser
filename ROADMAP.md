# Feuille de route — Osmium Browser / Osmium Browser+

Ce fichier sert de mémoire au projet : on le met à jour à chaque étape terminée.

## Les deux versions

| | Osmium Browser | Osmium Browser+ |
|---|---|---|
| Moteur | Servo officiel (`servo/servo`, commit épinglé dans `Cargo.toml`) | Fork `Meifutakato/servo`, branche `osmium-patches` |
| Compilation | `./scripts/build.sh` | `./scripts/build.sh plus` |
| Binaire | `dist/osmium-browser` | `dist/osmium-browser-plus` |

Un seul code de navigateur (`src/`). Seul le moteur change.

## Cycle d'une modification du moteur

Servo interdit les contributions faites avec une IA (code, issues, commentaires) :
**on ne propose rien au projet Servo.** Les corrections restent dans notre fork.

1. Coder la modification dans le fork, branche `osmium-patches`.
2. La tester dans Osmium Browser+.
3. Garder Osmium Browser (sans +) sur Servo officiel : version de secours propre.
4. Si Servo corrige le même bug de son côté : supprimer notre correctif du fork à la mise à jour suivante.

Objectif : garder `osmium-patches` le plus petit possible (moins de conflits à chaque mise à jour de Servo).

### Correctifs actuellement dans osmium-patches

Base : Servo `0b15b34c`.

| Correctif | État |
|---|---|
| `net: Do not send URL credentials in the request target` — authentification HTTP (identifiant / mot de passe) | ✅ testé le 6 déc. 2026 (httpbin, « authenticated: true ») |

## Mettre à jour Servo (environ une fois par mois)

1. Choisir un nouveau commit de `servo/servo`, le mettre dans `Cargo.toml` (`rev = "…"`).
2. Mettre à jour `rust-toolchain.toml` si Servo a changé de version de Rust.
3. Rebaser `osmium-patches` du fork sur ce même commit.
4. Vérifier que la compilation GitHub Actions passe pour les deux versions.

## Phase 3bis — Stabilité, fonctionnalités, esthétique (ordre validé le 02/12/2026)
- [x] Journal des plantages : `~/.local/share/osmium-browser/plantages.log`
- [x] Fenêtre réduite : ne plante plus (redimensionnement à 0 ignoré)
- [x] Icône Osmium Browser (menu, barre des tâches) + nom de fenêtre
- [x] Restauration des onglets au démarrage
- [x] Pages d'erreur Osmium en français (réseau + certificat), menu clic droit traduit
- [x] Favicons dans les onglets et les favoris (enregistrées dans favicons/)
- [x] Vraies icônes vectorielles pour les boutons (← → ⟳ ★ historique + ×)
- [x] Page « Nouvel onglet » Osmium (accueil.html : recherche + favoris en tuiles)
- [x] Page « Applications installées » (liste, ouvrir, désinstaller)
- [x] Suggestions dans la barre d'adresse (favoris + historique)
- [x] Zoom (Ctrl+ / Ctrl− / Ctrl+0) et curseur de la page (main sur les liens)
- [x] Menu clic droit, listes déroulantes <select>, alert/confirm/prompt, choix de fichier/couleur, mot de passe HTTP, autorisations (dialog.rs, repris de servoshell)
- [x] Paramètres : moteur de recherche (DuckDuckGo, Qwant, Ecosia, Startpage, Brave, Google), rouvrir les onglets ou non

## Limites connues de Servo (pistes pour Osmium Browser+)
- **Authentification HTTP** (05/12/2026) : la fenêtre identifiant / mot de passe s'affiche,
  mais après « Se connecter » la page échoue avec `client error (SendRequest)`
  (testé sur httpbin.org/basic-auth/osmium/test avec les bons identifiants).
- **Vérification Cloudflare** (« Vérifiez que vous êtes humain ») : tourne en boucle
  (testé sur jigsaw.w3.org/HTTP/Basic/). Concerne de nombreux sites protégés par Cloudflare.
- **Service workers** : support partiel (mode hors ligne des PWA).

## Phases

### Phase 1 — Navigateur de base ⏳ en cours
- [x] Squelette Rust, deux versions (communauté / plus)
- [x] Fenêtre Servo qui charge une page (adresse en argument, sinon page d'accueil)
- [x] Souris (clic, déplacement, molette) et clavier transmis à la page
- [x] Raccourcis : Alt+← / Alt+→ (historique), F5 / Ctrl+R (recharger), Alt+Début (accueil)
- [x] Titre de la page dans la barre de titre
- [x] Scripts : dépendances Arch, swap, compilation (option `--low-ram`)
- [x] Compilation automatique sur GitHub Actions (binaires téléchargeables)
- [x] Premier lancement réussi sur OsmiumOS (DuckDuckGo s'affiche, 30/11/2026)
- [x] Barre d'adresse (Ctrl+L) + boutons ← → ⟳ — interface egui, comme servoshell
- [x] Fenêtre maximisée à l'ouverture (s'adapte à l'écran)
- [x] Barre d'adresse testée sur OsmiumOS (sélection au clic corrigée)
- [x] Changement du curseur (main sur les liens)

### Phase 2 — Interface Osmium
- [x] Onglets : barre d'onglets, + et ×, clic molette, Ctrl+T / Ctrl+W / Ctrl+Tab
- [x] Favoris (★, Ctrl+D, barre des favoris) et historique (🕘, Ctrl+H, recherche) — ~/.local/share/osmium-browser/donnees.json
- [x] Thème aux couleurs d'OsmiumOS (sombre bleu nuit, accents bleu/violet)
- [x] Liens qui ouvrent un nouvel onglet (`target="_blank"`, `window.open`)
- [x] Fluidité : pas de blocage fenêtre cachée (Hyprland), page redessinée seulement si elle change
- [x] Téléchargements (Servo n'en a pas) : liens vers des fichiers et `<a download>` → ~/Téléchargements, Ctrl+J (sans les cookies du site)
- [x] Rechercher dans la page (Ctrl+F, Entrée / Maj+Entrée)
- [x] Plein écran : vidéos (API Fullscreen) et F11, Échap pour sortir
- [x] Lecteur Osmium : vidéos YouTube lues par mpv + yt-dlp (Servo n'a pas les Media Source Extensions) — réglable dans les Paramètres

### Phase 3 — Installation des PWA
- [x] Détection de `<link rel="manifest">` et bouton « Installer l'appli »
- [x] Lecture du manifest (nom, icônes, start_url)
- [x] Création du raccourci `.desktop` + icône dans `~/.local/share/applications/`
- [x] Mode appli (`--app`) : fenêtre sans interface, profil séparé par PWA, nom de fenêtre propre
- [x] Gérer les applications installées (liste, désinstaller)
- [ ] Couleur de thème du manifest (`theme_color`)

### Phase 4 — Intégration à OsmiumOS ✅
- [x] Paquet Arch `osmium-browser-bin` + dépôt pacman `osmium` (release « depot », fabriqué par GitHub Actions)
- [x] Navigateur par défaut d'OsmiumOS (osmiumos : phase7y_navigateur.sh ; ISO : paquet + /etc/xdg/mimeapps.list)

### Phase 5 — Osmium Browser+ : correctifs de Servo
- [x] Authentification HTTP (correctif dans osmium-patches, testé) ; mot de passe retiré de la barre d'adresse, de l'historique et de la session
- [ ] Vérification Cloudflare (à étudier)
- [x] Page de résultats YouTube vide : IntersectionObserver activé + correctif (bloc resté `hidden`) — fonctionne le 10 déc. 2026
- [ ] Icônes YouTube en ronds gris, menu de gauche absent
- [ ] YouTube : taille et espacement des cadres de vidéos pas propres (signalé le 25 déc. 2026) — à étudier : mise en page en grille / flex et rapport largeur-hauteur (aspect-ratio) dans Servo
- [ ] Icônes en carrés noirs (Wikipédia)
- [ ] Media Source Extensions (servo/servo#22416) — projet de fond, lecture des vidéos YouTube dans la page

### Phase 5b — Service workers (mode hors ligne des PWA)
- [ ] Étudier l'état des service workers dans Servo
- [ ] Contributions dans `osmium-patches` + PR vers Servo

## Journal

- 2026-11-29 — Création du projet, du fork et de la branche `osmium-patches`. Squelette de la phase 1.
- 2026-11-30 — Les deux versions compilent sur GitHub Actions. Premier lancement réussi sur OsmiumOS.
- 2026-11-30 — Barre d'adresse egui + boutons, fenêtre maximisée.
- 2026-12-01 — Barre d'adresse validée sur OsmiumOS. Polices CJK/emoji ajoutées aux dépendances.
- 2026-12-01 — Onglets.
- 2026-12-01 — Style OsmiumOS.
- 2026-12-01 — Favoris et historique.
- 2026-12-01 — Installation des PWA (phase 3).
- 2026-12-05 — Phase 4 : paquet Arch, dépôt pacman osmium, intégration OsmiumOS et ISO.

## Diffusion sur toutes les distributions (décidé le 10 déc. 2026)

Ordre :
1. Finir les vérifications (YouTube, sites courants).
2. Confort : toutes les langues (choix automatique selon le système), premier lancement guidé
   (moteur de recherche, import des favoris Firefox / Chrome, navigateur par défaut), mode de
   secours graphique, test sous X11, page « ce qui ne marche pas encore ».
   - ✅ (25 déc. 2026) Toutes les langues : 14 langues (arabe, hébreu, persan plus tard : écriture de droite à gauche).
   - ✅ (25 déc. 2026, à tester) Premier lancement guidé : langue, moteur, import des favoris
     (Chromium, Chrome, Brave, Vivaldi, Edge, Opera, Firefox, LibreWolf, Floorp, Zen ; aussi en Flatpak),
     navigateur par défaut (xdg-settings + xdg-mime). Paramètres › « Revoir le premier lancement ».
   - ✅ (25 déc. 2026, à tester) Mode de secours graphique : s'active tout seul si le démarrage
     précédent a planté (affichage par le processeur, Mesa llvmpipe), case dans les Paramètres,
     `osmium-browser --secours` et entrée « mode de secours » dans le menu des applications.
   - ✅ (26 déc. 2026) Barre d'adresse : un chemin de fichier (« /home/… », « ~/… ») ouvre le fichier au lieu de le chercher.
   - ✅ (25 déc. 2026, à tester) Page « Ce qui ne marche pas encore » (Paramètres), traduite.
   - 🔄 (27 déc. 2026) Flatpak : paquet unique pour toutes les distributions (release « flatpak »),
     construit par la CI sur le runtime freedesktop 25.08 ; mpv, notifications et navigateur par
     défaut passent par `flatpak-spawn --host`. Ensuite : dépôt Flatpak avec mises à jour, AppImage.
   - ⬜ Test sous X11 (le code est prêt : `WAYLAND_DISPLAY= osmium-browser` pour essayer sous XWayland).
3. Publier : AppImage + dépôt Flatpak à nous (GitHub), puis .deb / .rpm.
4. Flathub plus tard : manifeste écrit à la main par Meifutakato, aide de l'IA déclarée
   (règle Flathub d'octobre 2026).
5. ✅ (24 déc. 2026, avancé ; vérifié le 26 déc. : r64 → r65 par le bouton « Mettre à jour ») Mises à jour d'Osmium Browser par Osmium Store : section « Applis OsmiumOS »
   de Mes applis, installation par le service osmium-maj (commande « paquet »), aussi la nuit.
