# VTA VI

Un launcher Windows pour jouer à la version console de GTA VI sur PC avec un émulateur :
**skuza** (le principal), **larp**, **VIctory** ou **Darner**. Il prépare tout avant de lancer le
jeu : profil console, frame generation, saves, temps de jeu, mods et statut Discord.

> **Aucun fichier du jeu n'est fourni.** Ni ici ni dans le setup. Il te faut ta propre copie du jeu.

## Ce qu'il fait

- **Un bouton JOUER** : lance l'émulateur avec les bons réglages, dans sa propre fenêtre console.
- **Profils console** : Xbox Series X ou Series S (plus rapide).
- **Niveau du PC** : Low end, Mid end, High end ou Ma config.
- **Frame generation** : FSR 3, DLSS FG ou Lossless, en X2, X3, X4 ou X6 (X6 avec MVFG sur skuza).
- **Saves** : plusieurs parties séparées (Nouvelle partie, Charger, Ajouter une save, Supprimer),
  avec le temps de jeu de chaque launcher.
- **Mods** : la fenêtre « Mods… » liste les mods (`.dll`, `.asi`) et les plugins/scripts VISE
  (`.asi`, `.luau`), les active ou désactive, et en ajoute depuis un fichier ou une archive
  (`.zip`, `.7z`, `.rar`).
- **Fermer les applis inutiles** : avant de jouer, ferme ce qui prend de la RAM et de la VRAM
  (navigateurs, autres launchers…), mais jamais Windows, l'émulateur, Steam, Discord, les outils
  de la carte graphique ou de la manette, OBS ni les terminaux. La liste s'affiche avant de fermer
  quoi que ce soit.
- **Statut Discord** « Joue à GTA VI », avec le logo.
- **Thème** clair ou sombre, et choix de la langue du jeu.

## Configuration conseillée

- Windows 10 ou 11, 64 bits.
- Carte graphique AMD RX 6000 ou plus, ou NVIDIA RTX, avec au moins 8 Go de VRAM.
- 16 Go de RAM.

## Installation

1. Télécharge `VTA VI Setup.exe` dans les [Releases](../../releases).
2. Lance-le : il installe le launcher et l'émulateur skuza, puis crée un raccourci « VTA VI (skuza) ».
3. Choisis `game_scarlett_master.exe` dans le dossier de ton jeu : le setup te le propose, sinon
   le launcher le demande au premier « JOUER ».

## Le nom du fichier compte

Le launcher prend ses réglages d'après son propre nom :

| Fichier | Réglages | Temps de jeu |
|---|---|---|
| `VTA VI skuza.exe` | `VTA VI skuza.ini` | `VTA VI skuza temps de jeu.txt` |
| `VTA VI.exe` | `VTA VI.ini` | `VTA VI temps de jeu.txt` |

Si tu renommes l'exe, il ne retrouve plus ses réglages ni ton temps de jeu. Renomme aussi le
`.ini` et le fichier de temps de jeu, ou garde le nom d'origine.

## Options

| Option | Effet |
|---|---|
| Ray tracing | Reflets et ombres. Décoché : jusqu'à ~1,5 Go de VRAM libéré, utile sur les cartes de 8 Go. |
| Préparer les shaders avant de jouer | Compile les shaders d'abord (~5 min) au lieu de pendant le jeu. |
| Graphismes réduits | Moins de distance d'affichage, d'herbe et de reflets, pour plus de fps. |
| FSR 4 complet | Image plus nette, des traînées sont possibles. |
| Version optimisée Zen 3 | Pour les Ryzen 5000 et plus récents. |
| Mode compatibilité | Plus lent, à essayer si le jeu plante. |
| Plein écran (F11) | Démarre en plein écran. |
| Vibrations de la manette | Active les vibrations. |

## En jeu (skuza)

| Touche | Effet |
|---|---|
| F9 | Panneau de performances (fps, VRAM). |
| F10 | Réglages en direct (upscaler, détail des textures…). |
| F11 | Plein écran. |

À éviter : changer le mode de l'upscaler dans F10 en pleine partie. Chaque changement prend
~1,5 Go de VRAM de plus, ce qui peut faire chuter les fps.

## Réglages avancés (`.ini`)

| Clé | Rôle |
|---|---|
| `repo=` | Dossier de l'émulateur. |
| `game=` | Chemin de `game_scarlett_master.exe`. |
| `extra=` | Variables en plus pour l'émulateur, séparées par `;` (ex. `LARP_TEXTURE_DETAIL=1`). |
| `keep=` | Applis à ne jamais fermer, séparées par `;` (ex. `keep=Spotify;notepad`). |
| `rt=` | `1` ray tracing activé, `0` désactivé. |

## Compiler

Il faut [Rust](https://rustup.rs) 1.85 ou plus récent.

```powershell
cargo build --release
cargo test --release
```

L'exe est dans `target\release\vta-vi.exe`. Renomme-le en `VTA VI skuza.exe` (ou un autre nom en
`VTA VI…`) à côté de ton `.ini`.

## Crédits

- Les émulateurs appartiennent à leurs auteurs : skuza (vodka) par skuza-oss, larp, VIctory et Darner.
- Ce launcher n'est lié ni à Rockstar Games ni à Take-Two.
