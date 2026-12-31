# VTA VI

A Windows launcher for playing the console version of GTA VI on PC through an emulator:
**skuza** (the main one), **larp**, **VIctory** or **Darner**. It sets everything up before
starting the game: console profile, frame generation, saves, play time, mods and Discord status.

> **No game files are included**, here or in the installer. You need your own copy of the game.

The launcher's interface is in French; the button names below are given as they appear in it.

## Features

- **One PLAY button** (« JOUER »): starts the emulator with the right settings, in its own console
  window.
- **Console profiles**: Xbox Series X, or Series S (faster).
- **PC tier**: Low end, Mid end, High end or « Ma config » (your own settings).
- **Frame generation**: FSR 3, DLSS FG or Lossless, at X2, X3, X4 or X6 (X6 uses MVFG on skuza).
- **Saves**: several separate playthroughs (new game, load, add a save, delete), with the play time
  of each launcher.
- **Mods**: the « Mods… » window lists mods (`.dll`, `.asi`) and VISE plugins and scripts (`.asi`,
  `.luau`), turns them on or off, and adds new ones from a file or an archive (`.zip`, `.7z`,
  `.rar`).
- **Online**: « EN LIGNE (SixM) » starts SixM. « Serveurs AmericasM » lists the public servers of
  [AmericasM](https://americasm.tech); « Rejoindre » opens AmericasM, installed separately, which
  starts the game with its own emulator and settings.
- **Close unused apps**: before playing, closes what takes RAM and VRAM (browsers, other
  launchers…), but never Windows itself, the emulator, Steam, Discord, the graphics card's or
  controller's software, OBS or terminals. The list is shown before anything is closed.
- **Discord status** "Playing GTA VI", with the logo.
- **Light or dark theme**, and a choice of the game's language.

## Recommended setup

- Windows 10 or 11, 64-bit.
- AMD RX 6000 series or newer, or NVIDIA RTX, with at least 8 GB of VRAM.
- 16 GB of RAM.

## Installation

1. Download `VTA VI Setup.exe` from the [Releases](../../releases).
2. Run it: it installs the launcher and the skuza emulator, and creates a « VTA VI (skuza) »
   shortcut.
3. Pick `game_scarlett_master.exe` in your game's folder: the installer offers to do it, otherwise
   the launcher asks on the first PLAY.

## The file name matters

The launcher reads its settings based on its own file name:

| File | Settings | Play time |
|---|---|---|
| `VTA VI skuza.exe` | `VTA VI skuza.ini` | `VTA VI skuza temps de jeu.txt` |
| `VTA VI.exe` | `VTA VI.ini` | `VTA VI temps de jeu.txt` |

If you rename the exe, it no longer finds its settings or your play time. Rename the `.ini` and the
play time file too, or keep the original name.

## Options

| Option | Effect |
|---|---|
| Ray tracing | Reflections and shadows. Off: frees up to ~1.5 GB of VRAM, useful on 8 GB cards. |
| Prepare shaders before playing | Compiles shaders first (~5 min) instead of during play. |
| Reduced graphics | Shorter draw distance, less grass and fewer reflections, for more fps. |
| Full FSR 4 | Sharper image; trails may appear. |
| Zen 3 optimized build | For Ryzen 5000 and newer. |
| Compatibility mode | Slower; try it if the game crashes. |
| Fullscreen (F11) | Starts in fullscreen. |
| Controller rumble | Turns rumble on. |

## In game (skuza)

| Key | Effect |
|---|---|
| F9 | Performance panel (fps, VRAM). |
| F10 | Live settings (upscaler, texture detail…). |
| F11 | Fullscreen. |

Avoid changing the upscaler mode in F10 mid-game: each change takes about 1.5 GB more VRAM, which
can make the frame rate drop.

## Advanced settings (`.ini`)

| Key | Purpose |
|---|---|
| `repo=` | The emulator's folder. |
| `game=` | Path to `game_scarlett_master.exe`. |
| `extra=` | Extra variables for the emulator, separated by `;` (e.g. `LARP_TEXTURE_DETAIL=1`). |
| `keep=` | Apps never to close, separated by `;` (e.g. `keep=Spotify;notepad`). |
| `rt=` | `1` ray tracing on, `0` off. |

## Building

You need [Rust](https://rustup.rs) 1.85 or newer.

```powershell
cargo build --release
cargo test --release
```

The exe is `target\release\vta-vi.exe`. Rename it to `VTA VI skuza.exe` (or another name starting
with `VTA VI`) next to your `.ini`.

## Credits

- The emulators belong to their authors: skuza (vodka) by skuza-oss, larp, VIctory and Darner.
- This launcher is not affiliated with Rockstar Games or Take-Two.
