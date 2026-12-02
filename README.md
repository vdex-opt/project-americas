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
  choices. Paths for your **game dump** and **EXE** with Browse pickers. **Recommended** reads your card's
  memory, the monitor, RAM and processor threads and sets the profile, DLSS mode, frame generation (off) and a steady
  30 fps by [foxhound's tiers](#recommended-settings); DLSS defaults to **Balanced**.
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

### foxhound v0.8.2 in this tree

[foxhound v0.8.2](https://github.com/readmet3xt-lab/foxhound/releases/tag/v0.8.2)'s runtime work is merged here
(numbers are foxhound's, from their RTX 4070 SUPER): console float ops (max, min, median of three, `0*x=0`
multiply) mapped to native NVIDIA instructions where bit-exact — night-city GPU work **8–10 ms less**, volumetric
light **5.0 → 1.2 ms**, tiled lighting **4.1 → 0.2 ms** (`VICTORY_HOST_FLOAT=0` turns it off); one GPU pass per
resource for change checks (`VICTORY_CARD_BATCH`); fewer CPU waits on submission (`VICTORY_SUBMIT_SPLIT`,
`VICTORY_ASK_FIRST`, `VICTORY_OFF_LINE`, on in the launch scripts); water lighting tiles all lit; GPU particle
emitters translated; FSR 3 frame generation with FidelityFX SDK 2.3.0; the ocean height map read back for both
consoles' layouts. Kept ours where both forks had the feature (Windows 10 D3D12 runtime, PlayStation pads, XAsync
completion: foxhound's rewrite stopped the title at start-up here).

### foxhound v0.8.3 in this tree

[foxhound v0.8.3](https://github.com/readmet3xt-lab/foxhound/releases/tag/v0.8.3) is merged too (numbers are
foxhound's, from a 12 GB RTX card with 32 GB of RAM):

- **Texture defaults** — a slot keeps showing its old texture until the new one is up (`VICTORY_KEEP_SHOWN=2`),
  the texture pass works through a copy of its queue (`VICTORY_QUEUE_SNAPSHOT=1`) and may take 24 ms a frame
  (`VICTORY_TEXTURE_STAGE_MS=24`), memory pressure judged by the PC's own size with more than 16 GB of RAM
  (`VICTORY_PRESSURE_RELATIVE=1`): short drives **~20 → ~25 fps** median (slowest tenth 17 → 19). Each turns
  back with `=1`, `=0`, `=16`, `=0`. With 16 GB of RAM the layer's memory copies are made smaller
  (`VICTORY_WINDOW_KB=1024`, `VICTORY_WINDOW_TAILS=1`).
- **Memory** — an upload-space pool, a tile pool, pooled objects, guard pages (`VICTORY_GUARD_PAGES_MOST`,
  `_HOT_MS`), commit growth and pressure-aware trimming.
- **Upscaling and frame generation** — AMD **FSR upscaling** (FSR 4 where the driver offers it, else 3.1;
  `VICTORY_FSR_UPSCALE`, set to `auto` here: used only where DLSS upscaling is not available, from AMD's
  `amd_fidelityfx_upscaler_dx12.dll` in `amd-sdk\FidelityFX\bin`), a frame-generation gate
  (`VICTORY_FRAMEGEN_MIN_FPS=30` holds it off under 30 fps), **3440×1440** output (`VICTORY_NATIVE_ULTRAWIDE`),
  DLSS Ultra Performance.
- **Shaders** — loop trip counts, native integer ops, null views, buffer-store lowering, mesh/pixel linking under
  the 32 KiB mesh-output limit, a BVH-builder stub (`VICTORY_BVH_STUB`).
- **Title profiles** — see [below](#title-profile).

Kept ours where both forks built the same thing: hardware DXR ray tracing (foxhound's start-up check, per-card
budget and shadow-ray binding added to it), live 2×–6× frame generation, the read-back pool, the NaN guard,
PlayStation pads, the F3 panel. Not taken: foxhound's per-wave meet lowering (it builds on wave code this tree
left out at v0.8.2) and its raw-HID pad fixes (our pad code does not have those bugs).

### Recommended settings

What the launcher's **Recommended** button and `scripts\play-americas.ps1` (auto mode) pick — foxhound's rules
(only a 12 GB card with 32 GB of RAM was measured by them; the rest follow from memory use):

| Card memory | RAM | Profile / output | DLSS (4K monitor) |
|---|---|---|---|
| under 10 GB | any | Series S | Performance |
| any | under 20 GB | Series S (the program holds 22–25 GB even so) | by card memory, as below |
| 10–19 GB | 20 GB+ | Series X 1440p (16 GB + 4K monitor: 4K) | Balanced (Performance) |
| 20 GB and more | 20 GB+ | Series X 1440p (4K monitor: 4K) | Quality (Balanced) |
| AMD | — | same profile and output by memory | off — FSR upscaling, else the game's own |

A steady **30 fps** for everyone; 60 stays a hand choice (busy city scenes stay near 20–30, so the rate swings,
and it wants 30 GB of RAM and 12 threads). **Frame generation is left off:** turn it on only where the F3 panel
shows a steady 30 *rendered* fps in busy scenes — generated frames over fewer feel worse than they look. With
16 GB of RAM keep a page file of at least 40 GB on an SSD (the game uses about 48 GB of memory in all).

### Title profile

Since v0.8.3 everything specific to the game — where its executable is patched (native 1440p / ultrawide output),
which of its shaders play which role, and the constant tables its packed (BCPack) textures need — lives in a
**title profile** kept **outside this repository** (as foxhound's; see [docs/title-profile-format.md](docs/title-profile-format.md)).
Without one the layer still runs, but at the stock output, without BCPack texture decoding and without the
profile's shader fixes (the log says so once). Install yours once per dump:

```powershell
victory title-profile install D:\path\to\profile.toml "D:\MyDump\game_scarlett_master.exe"
victory title-profile status "D:\MyDump\game_scarlett_master.exe"     # loaded / other-version / refused / not-loaded
```

It is checked against your executable (another build is refused) and copied to
`%LOCALAPPDATA%\foxhound\profiles\<hash>`. No profile is shipped here.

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
