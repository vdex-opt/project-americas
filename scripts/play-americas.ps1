# Starts the game on project-americas-recomp: hardware DXR ray tracing with the settings of scripts\play-hwrt.ps1
# (see PROVENANCE.md), adjusted for a one-die CPU and a 16 GB card, through scripts\play-foxhound.ps1 (Series X
# profile, 2560x1440, DLSS Balanced by default as foxhound v0.8.2; the F1 menu works as usual).
#
#   .\scripts\play-americas.ps1                          first run fetches DLSS (+ AMD FSR only on cards without
#                                                        DLSS frame generation); the game folder is read
#                                                        from victory.toml ([paths] game_dir); settings are
#                                                        picked automatically for this PC (-Auto).
#   .\scripts\play-americas.ps1 -Exe 'D:\MyDump\game_scarlett_master.exe'
#   .\scripts\play-americas.ps1 -Dlss performance        an explicit flag turns -Auto off for that field
#   .\scripts\play-americas.ps1 -Preload                 every shader and the loading pipelines made first
#   .\scripts\play-americas.ps1 -NoRt                    the stand-in light instead of ray tracing
#   .\scripts\play-americas.ps1 -WaterLightOff           the water's tiled light left out (hides dark water tiles)
#   .\scripts\play-americas.ps1 -FrameGen -FrameGenX 2   DLSS Frame Generation
#   .\scripts\play-americas.ps1 -Set 'VICTORY_SLOT_EVICT=1;VICTORY_THIN_THREADS=6'   add or override switches
#   .\scripts\play-americas.ps1 -DryRun                  show the setup + detected specs + chosen preset + the
#                                                        final play-foxhound.ps1 args, without fetching or launching
#   .\scripts\play-americas.ps1 -Setup                   force the first-run DLSS/FSR fetch;  -SkipSetup skips it
#
# Build first:  cargo build --release -p victory --features mimalloc
param(
    [string]$Exe,
    [ValidateSet('diag', 'release')][string]$Build = 'release',
    [ValidateSet('off', 'dlaa', 'quality', 'balanced', 'performance')][string]$Dlss = 'balanced',
    # 1440: output and scene 2560x1440; 1080to1440: scene 1920x1080 upscaled by the title; 4k: the stock 3840x2160.
    [ValidateSet('1440', '1080to1440', '4k')][string]$Res = '1440',
    # The Series S profile (1280x720 inside: faster, softer).
    [switch]$SeriesS,
    [ValidateRange(1, 1000)][int]$Fps = 30,
    [switch]$Preload,
    [switch]$NoRt,
    [switch]$WaterLightOff,
    # Textures a slot still shows are never let go (play-hwrt.ps1's setting: no pop-in, but a full card).
    [switch]$NoEvict,
    # DLSS Frame Generation (needs DLSS on): -FrameGenX frames shown for each one rendered (2 to 6).
    [switch]$FrameGen,
    [ValidateRange(2, 6)][int]$FrameGenX = 2,
    # mimalloc as it comes: freed memory given back to Windows after its usual delay (see below).
    [switch]$NoMimallocEnv,
    # Pick DLSS / resolution / Series X-or-S / frame generation from this PC's GPU + RAM. On by default when no
    # explicit -Dlss/-Res/-SeriesS/-FrameGen was given; an explicit flag always wins over the auto choice.
    [switch]$Auto,
    # First-run dependency fetch (DLSS + FSR). -Setup forces it; -SkipSetup never fetches.
    [switch]$Setup,
    [switch]$SkipSetup,
    # Print the resolved setup + specs + preset + play-foxhound.ps1 args and stop (no fetch, no launch).
    [switch]$DryRun,
    # 'NAME=value;NAME=value': switches added to, or put over, the ones below. An empty value takes one out.
    [string]$Set = ''
)
$repo = Split-Path $PSScriptRoot -Parent

# --- The title's exe: given, or game_dir from victory.toml. ---
if (-not $Exe) {
    # victory.toml is git-ignored and holds this PC's paths.
    $toml = Join-Path $repo 'victory.toml'
    if (Test-Path -LiteralPath $toml) {
        foreach ($line in Get-Content -LiteralPath $toml) {
            if ($line -match "^\s*game_dir\s*=\s*['""](.+)['""]\s*$") { $Exe = Join-Path $Matches[1] 'game_scarlett_master.exe'; break }
        }
    }
    if (-not $Exe -and -not $DryRun) { Write-Host 'No -Exe given and no game_dir in victory.toml (copy victory.example.toml to victory.toml and set it).'; return }
}

# --- Detect this PC's GPU (name + VRAM) and RAM. ---
function Get-Specs {
    $gpu = ''; $vramMb = 0
    $smi = Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue
    if ($smi) {
        try {
            $line = (& nvidia-smi.exe --query-gpu=name,memory.total --format=csv,noheader,nounits 2>$null | Select-Object -First 1)
            if ($line) { $p = $line -split ','; $gpu = $p[0].Trim(); $vramMb = [int]($p[1].Trim()) } # MiB
        } catch {}
    }
    if (-not $gpu) {
        # Win32_VideoController.AdapterRAM is a uint32 and caps at 4 GiB for larger cards (a WDDM limit), so VRAM
        # from here is only a floor; nvidia-smi above is exact.
        try {
            $vc = Get-CimInstance Win32_VideoController -ErrorAction Stop | Where-Object { $_.AdapterRAM -gt 0 } | Sort-Object AdapterRAM -Descending | Select-Object -First 1
            if ($vc) { $gpu = $vc.Name; $vramMb = [int]([math]::Round($vc.AdapterRAM / 1MB)) }
        } catch {}
        # The display driver's own 64-bit figure (AMD and Intel cards: no nvidia-smi), the largest card listed.
        try {
            $key = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
            $best = Get-ChildItem -LiteralPath $key -ErrorAction SilentlyContinue | Where-Object { $_.PSChildName -match '^\d{4}$' } | ForEach-Object {
                $q = $_.GetValue('HardwareInformation.qwMemorySize'); $n = $_.GetValue('DriverDesc')
                if ($q) { [pscustomobject]@{ Name = $n; Mb = [int]([uint64]$q / 1MB) } }
            } | Sort-Object Mb -Descending | Select-Object -First 1
            if ($best -and $best.Mb -gt $vramMb) { $vramMb = $best.Mb; if ($best.Name) { $gpu = $best.Name } }
        } catch {}
    }
    $ramGb = 0
    try { $ramGb = [int]([math]::Round((Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).TotalPhysicalMemory / 1GB)) } catch {}
    # The monitor's height in real pixels (Win32_VideoController reports the mode, whatever Windows' scaling is).
    $monitorH = 0
    try { $monitorH = [int](Get-CimInstance Win32_VideoController -ErrorAction Stop | Measure-Object CurrentVerticalResolution -Maximum).Maximum } catch {}
    [pscustomobject]@{ Gpu = $gpu; VramMb = $vramMb; RamGb = $ramGb; MonitorH = $monitorH }
}

# --- Auto preset from the specs: foxhound v0.8.2's Recommended tiers by card memory (readmet3xt-lab/foxhound
# 2602512a; measured there on a 12 GB card only, the others follow from memory use: the Series X profile takes
# about 11.6 GB at 1440p):
#   under 10 GB    Series S profile, DLSS Performance
#   10 to 19 GB    Series X 1440p, DLSS Balanced (16 GB and a 4K monitor: 4K output, DLSS Performance)
#   20 GB and more Series X 1440p, DLSS Quality (4K monitor: 4K output, DLSS Balanced)
#   AMD            the same profile and output by memory, no DLSS (AMD FSR upscaling where its DLL is there,
#                  else the title's own FidelityFX upscaling)
# v0.8.3 (foxhound 4caeda24): under 20 GB of RAM the Series S profile whatever the card (the program holds 22 to
# 25 GB even as Series S, about 28 GB as Series X); frame generation left off (foxhound's rule: only where a
# steady 30 fps is rendered without it; generated frames over fewer feel worse than they look; -FrameGen turns it
# on by hand). Frame rate: a steady 30 (the -Fps default) for everyone. ---
function Get-AutoPreset($spec) {
    $vramGb = if ($spec.VramMb -gt 0) { [math]::Round($spec.VramMb / 1024.0, 1) } else { 0 }
    $gen = 0
    if ($spec.Gpu -match 'RTX\s*50') { $gen = 50 }
    elseif ($spec.Gpu -match 'RTX\s*40') { $gen = 40 }
    elseif ($spec.Gpu -match 'RTX\s*30') { $gen = 30 }
    elseif ($spec.Gpu -match 'RTX\s*20') { $gen = 20 }
    $amd = $spec.Gpu -match 'AMD|Radeon'
    $monitor4k = $spec.MonitorH -ge 2160

    # Unknown card or no memory reading: Series X 1440p, DLSS Balanced, no frame generation.
    $p = [pscustomobject]@{ Dlss = 'balanced'; Res = '1440'; SeriesS = $false; FrameGen = $false; FrameGenX = 2 }
    if ($vramGb -gt 0 -and $vramGb -lt 10) {
        $p.SeriesS = $true; $p.Dlss = 'performance'
    } elseif ($spec.RamGb -gt 0 -and $spec.RamGb -lt 20) {
        $p.SeriesS = $true   # DLSS by card memory as Series X would (10-19 GB: Balanced, 20+: Quality)
        if ($vramGb -ge 19.5) { $p.Dlss = 'quality' }
    } elseif ($vramGb -ge 19.5) {
        if ($monitor4k) { $p.Res = '4k'; $p.Dlss = 'balanced' } else { $p.Dlss = 'quality' }
    } elseif ($vramGb -ge 15.5 -and $monitor4k) {
        $p.Res = '4k'; $p.Dlss = 'performance'
    } # else 10 to 19 GB: Series X 1440p, DLSS Balanced (the default above).
    if ($amd) { $p.Dlss = 'off' }
    $p
}

$spec = Get-Specs
$preset = Get-AutoPreset $spec
# AMD FSR 3 frame generation is only the fallback for cards WITHOUT DLSS frame generation (RTX 40/50 have DLSS FG).
# So on an RTX 40/50 we do not fetch AMD's files at all; everyone else (RTX 20/30, non-NVIDIA) gets FSR.
$needFsr = ($spec.Gpu -notmatch 'RTX\s*[45]0')

# Auto is the default only when the caller gave no explicit graphics flag.
$explicitGfx = $PSBoundParameters.ContainsKey('Dlss') -or $PSBoundParameters.ContainsKey('Res') -or $PSBoundParameters.ContainsKey('SeriesS') -or $PSBoundParameters.ContainsKey('FrameGen') -or $PSBoundParameters.ContainsKey('FrameGenX')
if (-not $PSBoundParameters.ContainsKey('Auto')) { $Auto = -not $explicitGfx }

# Auto fills only the fields the caller did not set explicitly.
if ($Auto) {
    if (-not $PSBoundParameters.ContainsKey('Dlss')) { $Dlss = $preset.Dlss }
    if (-not $PSBoundParameters.ContainsKey('Res')) { $Res = $preset.Res }
    if (-not $PSBoundParameters.ContainsKey('SeriesS')) { $SeriesS = [bool]$preset.SeriesS }
    if (-not $PSBoundParameters.ContainsKey('FrameGen')) { $FrameGen = [bool]$preset.FrameGen }
    if (-not $PSBoundParameters.ContainsKey('FrameGenX')) { $FrameGenX = $preset.FrameGenX }
}

Write-Host ("GPU: {0}  VRAM: {1}  RAM: {2} GB  Monitor: {3}" -f ($(if ($spec.Gpu) { $spec.Gpu } else { 'unknown' })), ($(if ($spec.VramMb -gt 0) { "$([math]::Round($spec.VramMb/1024.0,1)) GB" } else { 'unknown' })), $spec.RamGb, ($(if ($spec.MonitorH -gt 0) { "$($spec.MonitorH)p" } else { 'unknown' })))
if ($Auto) { Write-Host ("Auto preset: {0}, DLSS {1}, {2}{3}" -f ($(if ($SeriesS) { 'Series S' } else { "Series X $Res" }), $Dlss, ($(if ($FrameGen) { "Frame Gen ${FrameGenX}x" } else { 'no Frame Gen' })), '')) }
else { Write-Host "Auto off (explicit flags given)." }

# --- First-run dependency fetch: NVIDIA DLSS + AMD FSR. Guarded by a marker; -Setup forces, -SkipSetup skips. ---
$marker = Join-Path $repo '.americas-ready'
$needSetup = $Setup -or (-not $SkipSetup -and -not (Test-Path -LiteralPath $marker))

# --- The fork's switches (scripts\play-hwrt.ps1, adjusted; PROVENANCE.md). ---
$more = @{
    # Our threads beside the title's. VICTORY_OTHER_LLC and VICTORY_THIN_THREADS=6 of play-hwrt.ps1 are for CPUs
    # of two dies (PROVENANCE.md); on one die they are left out (8 list translators, the default).
    # Guarded textures nothing wrote are hashed every 64th frame, not every 8th.
    VICTORY_TEXTURE_HASH_EVERY = '64'
    # Prepare the next submission while the last is sent (PR #1066); the write watch asked beside the first
    # steps (foxhound v0.8.2, PR #80; in foxhound's base switch set too).
    VICTORY_SUBMIT_SPLIT = '1'; VICTORY_OFF_LINE = '1'; VICTORY_ASK_FIRST = '1'
    # The title's write faults handled beside the guards (if white screens appear, remove).
    VICTORY_FAULT_UNLOCKED = '1'; VICTORY_STORE_BESIDE = '1'; VICTORY_COPY_BESIDE = '1'
    # Texture streaming for cards over 12 GB (upstream PR #532's numbers).
    VICTORY_TEXSPK_PASS_MS = '16'; VICTORY_TEXTURE_CATCHUP = '1'; VICTORY_TEXTURE_STAGE_MS = '24'
    # Slot eviction stays on (play-foxhound.ps1's VICTORY_SLOT_EVICT=1; play-hwrt.ps1 turns it off): without it
    # a 16 GB card sat at its line after two or three minutes and thousands of textures waited for room.
    VICTORY_TEXTURE_ROOM_PERCENT = '90'
    # Pipelines: wait at most 30 ms for one, 12 makers at normal priority; the card not kept awake.
    VICTORY_PIPELINE_WAIT_MS = '30'; VICTORY_PIPELINE_LOWEST = '0'; VICTORY_PIPELINE_WORKERS = '12'; VICTORY_PIPELINE_SLOW = '0'
    VICTORY_CARD_AWAKE = '0'; VICTORY_PASSES_HOT = '1'; VICTORY_HELPER_PRIORITY = '1'
    # A 32 GB PC runs with under 2 GB free: windows are kept 30 s before they are let go, and spare buffers and
    # the read-back pool are kept under memory pressure (both made page-fault storms when given back at once).
    VICTORY_WINDOW_IDLE_MIN_MS = '30000'; VICTORY_PRESSURE_KEEP = '1'
    # The free-RAM floor stays off here: its default (3072 MB) would hold back texture staging for the whole
    # run on this PC, which never has that much free. -Set 'VICTORY_FREE_FLOOR_MB=1536' tries it.
    VICTORY_FREE_FLOOR_MB = '0'
}
if (-not $NoRt) {
    # Hardware ray tracing (dakisback2's hwrt.rs): the title's own ray-traced light, no stand-in ambient light.
    $more.VICTORY_HW_RT = '1'; $more.VICTORY_AMBIENT = '0'
    # With the title's ray tracing running: no stand-in reflections beside it (they are drawn at half the scene's
    # size), and none of the precompiled lighting pipelines left out (ambient_map, indirect_diffuse_lighting:
    # they are left out for the stand-in light, where they made white specks).
    $more.VICTORY_AMBIENT_SPECULAR = '0'; $more.VICTORY_PRECOMPILED_SKIP = 'none'
}
# DLSS preset K, and the mip bias the title itself asks for at the scene's size (-1.585 at Quality), which the
# sampler translation otherwise drops. With the two above these took most of the grain off water and textures.
$more.VICTORY_DLSS_PRESET = 'k'; $more.VICTORY_MIP_BIAS_TITLE = '1'
# The geometry stage (the title's voxelizing draws: vertex, geometry and pixel programs in one pipeline)
# translates, but no such pipeline has been made or drawn on a card with this tree yet: off until tried.
# -Set 'VICTORY_GEOMETRY_STAGE=1' tries it.
$more.VICTORY_GEOMETRY_STAGE = '0'
# foxhound v0.8.3: on a 16 GB PC the layer's copies of the program's memory are made smaller (play-foxhound.ps1
# sets VICTORY_PRESSURE_RELATIVE above 16 GB itself).
if ($spec.RamGb -gt 0 -and $spec.RamGb -le 16.5) { $more.VICTORY_WINDOW_KB = '1024'; $more.VICTORY_WINDOW_TAILS = '1' }
# AMD FSR upscaling where DLSS upscaling is not available (an AMD or Intel card), from AMD's FidelityFX DLLs in
# amd-sdk\FidelityFX\bin when they are there (amd_fidelityfx_upscaler_dx12.dll; without it the log says so once).
$more.VICTORY_FSR_UPSCALE = 'auto'
$fxDir = Join-Path $repo 'amd-sdk\FidelityFX\bin'
if (Test-Path -LiteralPath $fxDir) { $more.VICTORY_FIDELITYFX_DIR = $fxDir }
if ($WaterLightOff) { $more.VICTORY_WATER_LIGHT = '0' }
if ($NoEvict) { $more.VICTORY_SLOT_EVICT = '0' }
foreach ($pair in ($Set -split ';')) {
    if ($pair -match '^\s*(VICTORY_[A-Z0-9_]+)\s*=(.*)$') {
        if ($Matches[2].Trim()) { $more[$Matches[1]] = $Matches[2].Trim() } else { $more.Remove($Matches[1]) }
    }
}

# --- The play-foxhound.ps1 call (built once so -DryRun can print it). ---
$fh = @{
    Exe = $Exe; Build = $Build; Dlss = $Dlss; Res = $Res; Fps = $Fps; More = $more
    SeriesS = [bool]$SeriesS; Preload = [bool]$Preload; FrameGen = [bool]$FrameGen; FrameGenX = $FrameGenX; NoFrameGenReady = $true
}

if ($DryRun) {
    Write-Host ''
    Write-Host '--- DRY RUN (nothing fetched, nothing launched) ---'
    $fsrNote = if ($needFsr) { ' + get-amd-fsr.ps1 (FSR, no DLSS FG on this GPU)' } else { ' (AMD FSR skipped: RTX 40/50 has DLSS FG)' }
    Write-Host ("First-run setup: {0}" -f ($(if ($needSetup) { "YES -> get-nvidia-sdks.ps1 (DLSS)$fsrNote; victory.exe fetches the Win10 D3D12 runtime itself" } else { "no (marker $marker present, or -SkipSetup)" })))
    Write-Host ("Exe: {0}" -f ($(if ($Exe) { $Exe } else { '(from victory.toml at launch)' })))
    Write-Host 'play-foxhound.ps1 args:'
    foreach ($k in 'Exe', 'Build', 'Dlss', 'Res', 'SeriesS', 'Fps', 'Preload', 'FrameGen', 'FrameGenX', 'NoFrameGenReady') { Write-Host ("  -{0} {1}" -f $k, $fh[$k]) }
    Write-Host '  -More (env overrides):'
    foreach ($k in ($more.Keys | Sort-Object)) { Write-Host ("      {0}={1}" -f $k, $more[$k]) }
    return
}

if ($needSetup) {
    Write-Host 'First run: fetching NVIDIA DLSS (NVIDIA''s files, ~70 MB)...'
    try { & (Join-Path $PSScriptRoot 'get-nvidia-sdks.ps1') } catch { Write-Warning "DLSS fetch failed: $_  (the game still runs without DLSS / frame generation)" }
    if ($needFsr) {
        # No DLSS frame generation on this card (not RTX 40/50): AMD FSR 3 is the frame-gen fallback.
        Write-Host 'No DLSS frame generation on this GPU; fetching AMD FSR 3 (AMD''s files, ~30 MB)...'
        try { & (Join-Path $PSScriptRoot 'get-amd-fsr.ps1') } catch { Write-Warning "FSR fetch failed: $_  (the game still runs without AMD FSR frame generation)" }
    } else {
        Write-Host 'RTX 40/50 detected: DLSS frame generation is available, so AMD FSR is not fetched.'
    }
    # victory.exe fetches the Windows 10 Direct3D 12 runtime itself on its first start, so it is not fetched here.
    Set-Content -LiteralPath $marker -Value "first-run fetch done $(Get-Date -Format s)`r`n"
}

# mimalloc (the build's allocator with --features mimalloc) keeps freed memory instead of giving it back to
# Windows and taking it again every frame: on a 32 GB PC that gave 57 % fewer page faults and steadier frames.
# The variables are mimalloc's own; play-foxhound.ps1 clears only VICTORY_ ones.
if ($NoMimallocEnv) { Remove-Item Env:MIMALLOC_PURGE_DELAY, Env:MIMALLOC_ARENA_EAGER_COMMIT -ErrorAction SilentlyContinue }
else { $env:MIMALLOC_PURGE_DELAY = '-1'; $env:MIMALLOC_ARENA_EAGER_COMMIT = '1' }

& (Join-Path $PSScriptRoot 'play-foxhound.ps1') @fh
