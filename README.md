# Osmium Browser

Navigateur web d'**OsmiumOS**, construit sur le moteur européen et libre [Servo](https://servo.org) (Rust).

Deux versions, un seul code :

- **Osmium Browser** — utilise Servo officiel, sans modification.
- **Osmium Browser+** — utilise [notre fork de Servo](https://github.com/Meifutakato/servo/tree/osmium-patches), avec nos propres corrections du moteur.

⚠ Projet en tout début de développement (phase 1). Voir [ROADMAP.md](ROADMAP.md).

## Installer sur OsmiumOS / Arch Linux (paquet)

Osmium Browser est publié dans un dépôt pacman (`osmium`), voir [packaging/README.md](packaging/README.md).
Sur OsmiumOS : `sudo bash /root/osmiumos/phase7y_navigateur.sh wylan` (installe, règle le navigateur par défaut).
Mises à jour : `sudo pacman -Syu`.

## Récupérer le navigateur sans compiler

Le plus simple : `./scripts/mettre-a-jour.sh` télécharge et installe la dernière version.

Chaque modification est aussi compilée par GitHub :
onglet **Actions** → dernière exécution réussie → **Artifacts** → `osmium-browser-linux-x86_64`.

Il faut quand même les bibliothèques de Servo : `sudo ./scripts/install-deps-arch.sh`

## Compiler sur OsmiumOS

```bash
sudo ./scripts/install-deps-arch.sh   # une seule fois
sudo ./scripts/swap.sh                 # si moins de 16 Go de RAM
./scripts/build.sh --low-ram           # ou : ./scripts/build.sh plus --low-ram
./dist/osmium-browser                  # ou : ./dist/osmium-browser servo.org
```

La première compilation est longue (Servo est un gros projet) : compte 1 à 3 heures avec `--low-ram`.

## Raccourcis

| Touche | Action |
|---|---|
| Alt + ← / Alt + → | Page précédente / suivante |
| F5 ou Ctrl + R | Recharger |
| Alt + Début | Page d'accueil |
| Ctrl + L | Barre d'adresse |
| Ctrl + T / Ctrl + W | Nouvel onglet / fermer l'onglet |
| Ctrl + Tab / Ctrl + Maj + Tab | Onglet suivant / précédent |
| Clic molette sur un onglet | Fermer l'onglet |
| Ctrl + D | Ajouter / retirer des favoris |
| Ctrl + H | Historique |
| Ctrl + + / Ctrl + − / Ctrl + 0 | Zoom avant / arrière / normal |

## Licence

MPL 2.0, comme Servo. `src/keyutils.rs` est repris de servoshell (projet Servo).

## Mises à jour

Sur OsmiumOS, Osmium Browser se met à jour depuis **Osmium Store › Mes applis › Applis OsmiumOS** (bouton « Mettre à jour », ou automatiquement la nuit), sans mot de passe.
