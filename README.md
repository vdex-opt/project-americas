<div align="center">

<img src="docs/logo.jpg" alt="Project Americas" width="240">

# Project Americas

**An Xbox-to-Windows compatibility layer for your own dump of the Xbox Series open-world title — native on NVIDIA RTX, with a proper desktop launcher.**

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square)](LICENSE)
[![Stars](https://img.shields.io/github/stars/vdex-opt/project-americas-recomp?style=flat-square)](https://github.com/vdex-opt/project-americas-recomp/stargazers)
[![Last commit](https://img.shields.io/github/last-commit/vdex-opt/project-americas-recomp/main?style=flat-square)](https://github.com/vdex-opt/project-americas-recomp/commits/main)
[![Upstream](https://img.shields.io/badge/upstream-VIctory--NVIDIA-6e5494?style=flat-square&logo=github)](https://github.com/trustno1-coder/VIctory-NVIDIA)

![GPU](https://img.shields.io/badge/GPU-NVIDIA%20RTX-76b900?style=flat-square&logo=nvidia&logoColor=white)
![RAM](https://img.shields.io/badge/RAM-32%20GB%2B-informational?style=flat-square)
![OS](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4?style=flat-square&logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-1.88-b7410e?style=flat-square&logo=rust&logoColor=white)
![Status](https://img.shields.io/badge/open%20world-native%20on%20RTX-orange?style=flat-square)

</div>

---

> **No game files, code or assets are in this repository.** You need your own, legally obtained copy of the
> title. This project is not affiliated with, endorsed by, or associated with the title's developer or
> publisher, Rockstar Games, Take-Two, or NVIDIA. "Grand Theft Auto" and any key art shown in the launcher are
> trademarks and copyrights of their respective owners, used here only as placeholders in a personal,
> non-commercial fork. See [docs/asset-policy.md](docs/asset-policy.md).

## What this is

**Project Americas** is a fork of the **VIctory → VIctory-NVIDIA → foxhound** lineage — a
compatibility layer that runs an Xbox Series build of the title natively on Windows from files **you** supply,
tuned for **NVIDIA RTX** cards (DLSS, frame generation, and an optional hardware DXR path). Almost all of the
engine work is other people's; every piece and its author is listed in **[PROVENANCE.md](PROVENANCE.md)** and
[Credits](#credits).

What this branch adds on top is a **native desktop launcher** (`apps/launcher`, egui/eframe) so you don't have
to drive the layer from the command line: a game library, a Play button, the full in-game **F1 settings** as a
real settings page, a **mod-menu importer**, and single-player perks — all persisted to disk and wired into the
runtime.

## The launcher

```powershell
cargo run -p launcher          # or build: cargo build --release -p launcher
```

Built as `americas-launcher.exe` — or double-click **`Play-Launcher.cmd`**. Drop it next to your `victory.exe`
and it drives it directly; from a dev tree it falls back to `cargo run -p victory`.

- **Games** — cover-fit art hero (slideshow), a Play button that launches the runtime, collapsible sidebar,
  rounded frameless window.
- **Settings** — everyday graphics controls (ray tracing, DLSS mode + model, frame generation, console profile,
  preload) plus an **Advanced** group that mirrors the complete in-game **F1 menu** (read from the runtime's own
  menu table). Every option maps 1:1 to the real `VICTORY_*` variable and is written to
  `%LOCALAPPDATA%\victory\victory-settings.txt` — the same file the F1 menu writes — so the game starts with your
  choices. Paths for your **game dump** and **EXE** with Browse pickers.
- **Mods** — **Import mod**: pick a proxy-DLL mod menu; enabling it drops the DLL into a free proxy slot beside
  `victory.exe` (`winmm`, `version`, `dxgi`, …), the way the runtime loads mods; disabling removes only files the
  launcher placed. A **Perks** group (single-player cheats) staged to `cheats.toml` for a trainer.
- Everything persists to `americas-launcher.toml` beside the exe.

All settings round-trip and launch-wire; perks are **staged, not live** — the base runtime has no cheat hook yet,
so a trainer DLL is needed to act on `cheats.toml`.

## Quick start (the runtime)

**The easy way — one file, nothing to build:** download `victory.exe` from the
[upstream release](https://github.com/trustno1-coder/VIctory-NVIDIA/releases/latest), put it in the folder of
**your own dump** of the Xbox Series build (next to `game_scarlett_master.exe`), and run it. The first start
offers to fetch NVIDIA's DLSS files (~70 MB, from NVIDIA); say no and it still runs with its own upscaling.

**Build it yourself:** install [Rust](https://rustup.rs) and the
[VS Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) ("Desktop development with C++"):

```powershell
git clone https://github.com/vdex-opt/project-americas-recomp
cd project-americas-recomp
copy victory.example.toml victory.toml      # set game_dir to your dump's folder, outside this one
# NVIDIA DLSS + AMD FSR files are fetched automatically on the first launch (~100 MB)
cargo build --release -p victory --features mimalloc
cargo run -p launcher                        # the launcher, or use scripts\play-nvidia.ps1
```

Settings, saves, caches, logs and the NVIDIA/AMD downloads live under `%LOCALAPPDATA%\victory`. On Windows 10 the
first start also offers Microsoft's newer Direct3D 12 runtime (the game's shaders need shader model 6.6).

## Requirements & frame generation

Windows 10/11 (x64), AVX2 CPU, **32 GB+ RAM**, an SSD, and an **NVIDIA GeForce RTX** card with a recent driver.

| Your card | Frame generation | Limit |
|---|---|---|
| RTX 40 / 50 | **DLSS frame generation** | 2× on RTX 40; up to 6× needs RTX 50 |
| RTX 20 / 30 | **AMD FSR 3** (DLSS FG needs RTX 40+) | **2×**; DLSS upscaling still works |
| Other (no DLSS) | **AMD FSR 3** | **2×, Series S profile only**, untested here |

**In the game:** **F1** = settings menu (DLSS, frame generation, frame-rate cap, console profile, and more).
**F3** = stats panel (frame rate, frame generation, draws, GPU/memory).

For the full option list, hardware-RT branch notes, and measured numbers see the docs below and
[PROVENANCE.md](PROVENANCE.md).

## Performance

On this build's test machine — **GeForce RTX 5060 Ti 16 GB, Ryzen 7 7700, 32 GB RAM, Windows 11** — at the
Series X profile, 2560×1440, DLSS Quality with hardware ray tracing, it runs **up to the title's 30 fps
simulation cap**, with DLSS frame generation multiplying the *shown* rate on top.

**Reference measurements — GeForce RTX 5080 16 GB** (a different card; see [PROVENANCE.md](PROVENANCE.md)) —
Series X profile, 2560×1440 output, DLSS Quality, hardware ray tracing on. "Rendered FPS" is the layer's own
frame count; the title caps its simulation at 30 fps.

| Scene (by draw load) | Rendered FPS (RTX 5080) | Frame time |
|---|---|---|
| Light (~5–6.5k draws) | **~25 fps** | ~40 ms |
| Middle (~7–8k draws) | **~22–23 fps** | ~45 ms |
| Heaviest (≥9.5k draws) | **~19 fps** | ~55–58 ms |

- **DLSS frame generation** multiplies the *shown* rate on top — 2× / 4× / 6× (6× needs an RTX 50). By
  Streamline's own count it shows exactly 2, 4 and 6 frames per rendered one, e.g. ~25 rendered → **~100 shown at 4×**.
- Hardware DXR ray tracing costs only **~0–5 ms** over the software light estimate on the RTX 5080 reference card.
- Under the PortWatch rule (3840×2160 output, DLSS Quality, no frame gen) **on the RTX 5080 reference rig**:
  **17.9 fps** average (15.5 low / 20.2 high), 13.2 GB VRAM.
- Lower-end cards: pick **Software RT** or the **Series S** profile in the launcher (or let **Auto** choose) —
  both run faster. The in-game **F3** panel shows live FPS, frame time, draws, GPU and VRAM.

Numbers are from the branch measurements in [PROVENANCE.md](PROVENANCE.md); your mileage varies by GPU, CPU and scene.

## Docs

- [PROVENANCE.md](PROVENANCE.md) — every piece of code, its source and author.
- [docs/README-foxhound.md](docs/README-foxhound.md) — foxhound's own README (set-up, warming up, switches).
- [docs/architecture.md](docs/architecture.md) · [docs/findings.md](docs/findings.md) ·
  [docs/dlss.md](docs/dlss.md) · [docs/asset-policy.md](docs/asset-policy.md)

## Credits

A tree of other people's work with a little on top; the full history is kept.

- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by readmet3xt-lab — the base, and through it:
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and contributors — the loader, runtime
  services, the Direct3D 12 back end and the shader recompiler.
- **[trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA)** — the NVIDIA line this
  fork descends from, and the forks its README credits
  ([fxceless](https://github.com/fxceless/victory-fork),
  [avatarmanz](https://github.com/avatarmanz/VIctory-7900XTX),
  [codec-d/cool_fox](https://github.com/codec-d/cool_fox),
  [DexNom](https://github.com/DexNom/VIctory),
  [Belobug](https://github.com/Belobug/VIctory-Belobug-AMD) and others).
- Hardware ray tracing and the shader translator from
  **[dakisback2/VIctory-Nvidia-Linux](https://github.com/dakisback2/VIctory-Nvidia-Linux)**.
- NVIDIA Streamline, DLSS and Reflex are NVIDIA's, loaded at run time from a folder you supply.
- The launcher and this branch's additions, and much of the fork's code, were written with
  [Claude Code](https://claude.com/claude-code).

Every name and attribution is spelled out in **[PROVENANCE.md](PROVENANCE.md)**.

## License

**GPL-3.0-or-later**, as the whole lineage (VIctory and foxhound). See [LICENSE](LICENSE); the one file not
covered is named in [docs/asset-policy.md](docs/asset-policy.md). This repository and its releases contain **no
game files**.
