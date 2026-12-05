# Paquet Arch et dépôt pacman « osmium »

À chaque modification de `main`, GitHub Actions :

1. compile Osmium Browser ;
2. fabrique le paquet `osmium-browser-bin` (`packaging/arch/PKGBUILD`), version `0.2.0.r<n° de compilation>` ;
3. le publie dans la release **`depot`**, qui sert de **dépôt pacman** nommé `osmium`.

## Ajouter le dépôt à un Arch / OsmiumOS

Dans `/etc/pacman.conf`, à la fin :

```ini
[osmium]
SigLevel = Optional TrustAll
Server = https://github.com/Meifutakato/osmium-browser/releases/download/depot
```

Puis :

```bash
sudo pacman -Sy osmium-browser-bin
```

Les mises à jour arrivent ensuite avec `sudo pacman -Syu`, comme pour le reste du système.

Sur OsmiumOS, le script `phase7y_navigateur.sh` du dépôt `osmiumos` fait tout cela
(et règle Osmium Browser comme navigateur par défaut).

⚠ Les paquets ne sont pas encore signés (`SigLevel = Optional TrustAll`) : pacman fait
confiance au téléchargement HTTPS depuis GitHub. Signer les paquets avec une clé GPG est
une amélioration prévue.
