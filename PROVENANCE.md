# Where everything in this fork came from

This branch (`hwrt`) is a combination of other people's work plus a few fixes made here. Most of the
code is not ours. Every piece is listed below with its source, so that the credit stays with the people
who wrote it and so that anyone can take a piece back to where it came from. If you find something here
that is yours and is not credited, please open an issue and it will be fixed.

The integration, the fixes marked "written here" and the measurements were done with Claude Code
(Anthropic's AI coding assistant) working on the account owner's PC at their direction; commits carry a
`Co-Authored-By: Claude` line for that reason.

No game files are in this repository: no executables, shaders, caches, saves or captures. You need your
own copy of the game to run anything.

## Licence

GPL-3.0, as the whole lineage: Marvisak/VIctory's first commit (f4504f64) carries the `LICENSE` file that
every fork below keeps. Each piece below was public under that licence when it was taken.

## Lineage of the base

- [Marvisak/VIctory](https://github.com/Marvisak/VIctory): the original layer (loader, HLE, D3D12.X to
  D3D12 translation).
- [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA), at commit
  **63b902fe** (28 Nov 2026), is this branch's base, with its own history of contributors and the forks
  its README credits. Everything up to and including 63b902fe is theirs.

## The commits on top of 63b902fe, in order

| # | Commit | What it adds | Source |
| --- | --- | --- | --- |
| 1 | NVIDIA fixes, Ranxanat0r's loader hooks and upstream PRs #850, #884, #876 | CPU frame-preparation allocations and shadow lock contention; pooled UAV and ReadBack buffers; the loader hooks `VICTORY_RENDER_SCALE`, `VICTORY_OWN_UPSCALER`, `VICTORY_NO_WATCHDOG` and the ambient NaN guard; wide indirect dispatches and wave64 programs kept on 32-lane cards | PR [#850](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/850) by **t90**; PRs [#884](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/884) and [#876](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/876) by **Starchaser1024** (all closed upstream); the hooks and NaN guard from **Ranxanat0r**/cool_fox-dlss-ranxanat0r, commit 5fd0377 and its siblings (that repository is no longer on GitHub); the wide-dispatch and wave64 fixes written here |
| 2 | Build with Microsoft's mimalloc allocator | `--features mimalloc` | The idea from **TaynanGT**/Vice-Tay; the build feature written here |
| 3 | Retired resources batched per thread, chiplet switches, VIctory-reloaded's panel | `VICTORY_RETIRE_BATCH`, `VICTORY_*_LLC`, the F3 frame panel and its GPU-load reading | Retire batching and LLC switches written here; the panel from **Biskwit**/[VIctory-reloaded](https://github.com/Biskwit/VIctory-reloaded) (their 3315f29a and 3d2ef51c) |
| 4 | Upstream PR #1066 | `VICTORY_SUBMIT_SPLIT`, `VICTORY_OFF_LINE`: the next submission prepared while the last is sent | PR [#1066](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/1066) by **yeedgrthfgv** (closed upstream); the same change is in VIctory-reloaded (d5bd9d82 by Biskwit) |
| 5 | Shader translator: dakisback2's victory-shader crate, whole | Exact wave32 lowering of wave64 programs, RayQuery lifting of the title's BVH traversal loops, NaN guard on colour targets, early depth | **dakisback2**/[VIctory-Nvidia-Linux](https://github.com/dakisback2/VIctory-Nvidia-Linux) at 85b0b11b, unchanged (this commit alone does not build) |
| 6 | Hardware DXR 1.1 ray tracing from dakisback2, upstream c8f08560, and the glue | `VICTORY_HW_RT=1`: the title's XboxBvhBuilder calls become DXR acceleration structures (hwrt.rs, xboxbvh.rs, TLAS slots, the HWRT list op); a texture read back after its memory is reused is re-registered | **dakisback2** ecc49d5b and 72f8316a; **Manley.B**'s c8f08560 in trustno1-coder/VIctory-NVIDIA; the glue to this tree (adapter choice, compatibility functions) written here |
| 7 | Fix: aliasing barrier with no named resources | dakisback2's tree on Windows: Windows' runtime refuses an aliasing barrier naming a committed resource | Written here |
| 8 | Fix: hardware RT reads of title memory under `VICTORY_SOFT_VIEWS` | With soft views (this tree's default) hwrt.rs found nearly every vertex and index buffer unreadable: 7 BLAS instead of ~950, black frames and dark purple shading. Now it materializes the views before asking | Written here |
| 9 | Menu label, timeline spans and a diagnostics stub | Heat haze and decal defrag labelled "RUN (SLOWER)" (clean with this translator), diagnostics spans, a stub for dakisback2's breadcrumbs | Written here |
| 10 | Submitting thread: two small costs | Thread count worked out once; vectors reserved per list | Written here |
| 11 | Write faults ask about one page; upstream's two sift switches | `K32QueryWorkingSetEx` for the one page instead of `VirtualQuery` over a region; `VICTORY_FRONT_SIFT`, `VICTORY_FLUSH_SIFT` (off by default) | **KyleS98**/[VIctory-Neo](https://github.com/KyleS98/VIctory-Neo) 0fb1e38; **101Leafy**'s 4e42a1d8 and c2aaf907 in trustno1-coder/VIctory-NVIDIA (one hunk adapted by hand) |
| 12 | Two allocation cuts from VIctory-NVIDIA-LowStutter | A per-thread buffer for merged pieces; a fixed array in place of a collected vector | **tiadiff**/[VIctory-NVIDIA-LowStutter](https://github.com/tiadiff/VIctory-NVIDIA-LowStutter) e1701ebe (its send.rs part is not carried) |
| 13 | Descriptor slots: no AddRef when a slot is made again with what it held | `HostHeap::keep_ref` | Written here |
| 14 | This file, the README section and `scripts/play-hwrt.ps1` | Documentation and a launcher with the measured settings | Written here; the thread placement in the launcher follows VIctory-Neo's `VICTORY_OWN_CPUS` |
| 15 | Descriptors: per-thread shape numbers, shapes, and one lock per copy | Views of placed memory named without the shared table's lock; the title's descriptor copies mirrored per copy | Written here |
| 16 | victory-gpu: the windows crate's DXC feature | dakisback2's hwrt.rs tests build again | Follows dakisback2's Cargo.toml |
| 17 | Textures: `VICTORY_TEXTURE_HASH_EVERY` | Guarded textures nothing wrote are hashed every n-th frame (8 as before if not given; the launcher sets 64) | Written here |
| 18 | Ray tracing: structures the title no longer uses let go | A title buffer's release lets go of the structures built into it (`VICTORY_HW_RT_EVICT=0`: kept); a BLAS no TLAS named for 30 s (sampled on the card) is let go and built again if named later (`VICTORY_HW_RT_IDLE_S`); idle decoded index buffers go too. A 20-minute drive had kept 18 GB of structures on a 16 GB card; now 0.07-0.6 GB | Written here, after the ideas of **maren-halv**/[VIctory-DXR](https://github.com/maren-halv/VIctory-DXR)'s `evict_range` and `sweep_unreachable_blases_in` (no code taken) |
| 19 | Translator: dakisback2's 5485daf7 | Every one of the title's BVH ray queries lifted (368 skipped before, 0 after), BDD queries memoized, the last single-wave LDS fallbacks gone; translation 123 -> 78 s | **dakisback2**/[VIctory-Nvidia-Linux](https://github.com/dakisback2/VIctory-Nvidia-Linux) 5485daf7, its victory-shader changes as they are |
| 20 | Descriptors: keep_ref answers lock-free | A per-slot hint of what the slot holds, so `keep_ref` skips the slot's lock when nothing changes | Written here |
| 21 | Launcher: frames capped at 30; these notes | `play-hwrt.ps1 -Fps 30`: the title steps its world by at least 1/30 s a frame, so above 30 fps the game ran fast | Written here (the title's frame-rate code is described in upstream's `victory-loader/src/frame_rate.rs`) |

Also used as references while working, without code taken from them: maren-halv/VIctory-DXR (an earlier
native DXR route on AMD; commit 18 follows its eviction ideas), Kemerd/VIctory-NVIDIA-RT, DoubleGhosty/cool_fox, avatarmanz/VIctory-7900XTX and
DexNom/VIctory, and a PS5 gameplay video for how the scenes should look.

## What was measured, and how

One PC: GeForce RTX 5080 16 GB (Studio driver 621.24), Ryzen 9 5950X, 48 GB DDR4-3200, Windows 11.
Series X profile, 2560x1440 output with DLSS Quality (the scene at 1706x960), release builds with
mimalloc, 8-minute scripted runs from copies of a save at Jason's house (sunset; one at midday). Frame
times are the medians of the layer's once-a-second frame lines, grouped by how many draws a frame the
game made (light 5,000-6,500, middle 7,000-8,200, heaviest 9,500 or more), because the scenes in a run
differ.

| Build and settings | Light | Middle | Heaviest |
| --- | --- | --- | --- |
| dakisback2's own build, hardware RT | 103 ms | 118 ms | 144 ms |
| This branch at commit 4, no ray tracing (stand-in light) | 41.6 ms | 45.8 ms | 59.8 ms |
| This branch at commit 8, hardware RT, warm caches | 42.4 ms | 50.6 ms | 60.1 ms |
| This branch at commit 13, hardware RT, thread placement (two runs) | 41.3 / 42.0 ms | 46.1 / 46.9 ms | 60.1 / 55.0 ms |
| This branch at commit 17, `scripts/play-hwrt.ps1` settings incl. `VICTORY_TEXTURE_HASH_EVERY=64` (two runs) | 39.5 / 39.5 ms | 44.1 / 44.2 ms | 53.1 / 52.8 ms |
| The same, midday save | 44 ms | 46 ms | 54 ms |
| This branch at commit 19 (every ray query traced), the same settings (one run) | 41.1 ms | 45.6 ms | 57.9 ms |

So hardware ray tracing costs about 0-5 ms over the stand-in light here; with the launcher's settings the
branch runs about 25 fps in light scenes, 22-23 in middle ones and 19 in the heaviest. Commit 19 traces the
ray queries that were skipped before, which costs 1.5-4 ms a frame.

Under the PortWatch Lab's rule (3840x2160 output, DLSS Quality = 2560x1440 scene, no frame generation), at
commit 20 with these settings and hardware RT, a sunset save with a scripted walk: 17.9 fps on average, 15.5
at the lowest 5-second stretch, 20.2 at the highest, 13.2 GB of video memory.
The picture was checked against dakisback2's build and against PS5 footage of the same places: daylight,
bounce light on the walls, ray-traced shadows, the sea.

## Known limits

- Tested on one PC, one GPU vendor, Windows only. The thread placement in `play-hwrt.ps1` assumes a CPU of
  two dies (Ryzen 9 59x0 / 79x0 / 99x0); leave `VICTORY_OTHER_LLC` and `VICTORY_THIN_THREADS` out otherwise.
- The first run after a build or driver change is slow for a few minutes while the driver compiles the
  ~1,000 ray-tracing resolve pipelines; later runs use its cache.
- Heat haze and decal defrag stay left out by default (each costs ~4-8 ms in the heaviest scenes).
- A ray-traced object let go after 30 s unused is built again when a TLAS names it, about half a second
  later: until then it is missing from reflections and shadows (about 900 times in a 20-minute drive).
  `VICTORY_HW_RT_IDLE_S` sets the 30 s; 0 keeps everything, as before, and runs the card out of memory
  on long drives.
- Diagnostics code (timeline spans, counters) is still in; it costs nothing in release builds.
- What limits the frame now is the CPU: the thread that prepares each submission and the threads that
  translate the title's command lists. The GPU is about 55-65 % busy.

## Building and running

```
cargo build --release -p victory --features mimalloc
.\scripts\play-hwrt.ps1 -Exe <path to game_scarlett_master.exe>
```
