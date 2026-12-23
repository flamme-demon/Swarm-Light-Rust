# Swarm Light Rust

[English](README.md) · **Français**

Réglez vos claviers et souris ROCCAT et Turtle Beach sans Swarm. Une petite application native pour Linux et Windows, écrite en Rust avec GPUI.

![Page du clavier : effets, dégradés, luminosité et vitesse](images/keyboard-fr.png)

## Appareils pris en charge

| | Modèles |
| --- | --- |
| **Tout**, essayé sur de vrais appareils sous Linux | ROCCAT Vulcan Pro (pleine taille, `1e7d:30f7`), Turtle Beach Kone II (filaire, `10f5:5008`) |
| **Éclairage seulement**, jamais essayé sur un vrai appareil | **Claviers :** Vulcan 100, 120, TKL, TKL Pro, II, II Mini, II Max, II TKL Pro, Pyro, Magma, Magma Mini, Horde AIMO<br>**Souris :** Burst Core, Burst Pro, Kone Pro, Kone XP, Kone AIMO, Kone Pure Ultra, Kain 100, Kain 120, Kova AIMO |
| **Reconnus**, rien à régler pour l'instant | les autres claviers et souris de Swarm I et Swarm II, dont tous les modèles sans fil |

Si vous avez un modèle qui n'est pas entièrement pris en charge, « Copier sa fiche technique », dans l'application, donne ce qu'il faut pour l'ajouter. Elle ne contient ni numéro de série, ni frappe. Ouvrez un ticket (*issue*) avec cette fiche.

## Ce qu'elle fait

![Page de la souris : boutons, vitesse et lumière](images/mouse-fr.png)

- **Éclairage :** effets, dégradés, une couleur par touche, vitesse et luminosité.
- **Souris :** cinq vitesses de 50 à 26 000 DPI, fréquence, hauteur de décollage, anti-rebond, calibrage sur le tapis.
- **Touches et boutons :** raccourcis, touches multimédias, macros, programmes à ouvrir, Easy-Shift[+], mode jeu.
- **Cinq profils :** copier, exporter, importer, et changer tout seul quand un jeu démarre.
- **Effets et sons à la frappe**, coupés tant que vous ne les activez pas. Rien de ce que vous tapez n'est écrit ni envoyé.
- **Français et anglais**, sombre et clair.

Chaque changement est enregistré dans l'appareil après une copie de sécurité, puis relu et comparé. « Annuler » défait les changements un par un.

Sur les autres modèles, rien n'est enregistré : l'application leur prête des couleurs, puis leur rend leur lumière. Si un appareil ne se décrit pas exactement comme prévu, rien ne lui est envoyé.

![Un autre modèle, éclairage seulement](images/other-fr.png)

## Installer

Téléchargez la dernière version sur la page [Releases](https://github.com/flamme-demon/Swarm-Light-Rust/releases).

**Linux.** Décompressez l'archive et lancez `./peripheriques-linux`. Il faut une session Wayland ou X11 et Vulkan. Linux bloque d'office l'accès à ces appareils : l'application explique pourquoi elle en a besoin, puis le système demande votre mot de passe. Vous pouvez aussi copier vous-même les fichiers du dossier `udev` dans `/etc/udev/rules.d/`. La raison de chacun est écrite en tête.

**Windows 10 ou 11.** Décompressez l'archive et lancez `Peripheriques.exe`. Fermez Swarm avant. Le fichier n'est pas signé, donc Windows peut afficher un avertissement.

> [!WARNING]
> La version Windows est toute récente. Ses tests automatiques passent, mais personne ne l'a encore essayée avec un vrai appareil.

Sous Windows, la répétition des touches, le pointeur et la mise à jour du microprogramme restent l'affaire de Windows et de Swarm II.

## Ligne de commande

```sh
peripheriques-linux aide     # toutes les commandes
peripheriques-linux etat     # appareils branchés
```

## Compiler

```sh
git clone https://github.com/flamme-demon/Swarm-Light-Rust.git
cd Swarm-Light-Rust
cargo build --release --locked
```

Rust 1.100.1 est fixé dans `rust-toolchain.toml`. Sous Linux, il faut aussi les fichiers de développement de `libudev`, `fontconfig`, `freetype`, `wayland`, `xcb` et `xkbcommon`. `cargo test --locked` utilise des appareils simulés et ne touche jamais aux vôtres.

## Microprogramme

L'application télécharge les images officielles chez Turtle Beach et n'accepte que celles dont elle connaît l'empreinte. Aucune n'est fournie ici. Sous Linux, elle peut en installer une sur la Kone II, mais **cela n'a jamais été fait sur une vraie souris**. Swarm II reste le moyen sûr.

## Licence

[MIT](LICENSE-MIT) ou [Apache 2.0](LICENSE-APACHE), au choix. Aucun fichier des constructeurs n'est fourni.

Projet indépendant, sans lien avec Turtle Beach ni ROCCAT. Swarm, ROCCAT, Turtle Beach et les noms des appareils appartiennent à leurs propriétaires. L'éclairage des autres modèles s'appuie sur ce que les projets [OpenRGB](https://openrgb.org) et [Eruption](https://github.com/eruption-project/eruption) ont documenté.
