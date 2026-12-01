# Starts the game with hardware DXR ray tracing and the settings this fork was measured with (see PROVENANCE.md),
# through this tree's scripts\play-foxhound.ps1 (Series X profile, 2560x1440, DLSS Quality by default; its F1 menu
# works as usual). Build first:  cargo build --release -p victory --features mimalloc
# Usage: .\scripts\play-hwrt.ps1 -Exe <path to game_scarlett_master.exe> [-Build release|diag] [-Preload]
param([Parameter(Mandatory)][string]$Exe, [string]$Build = 'release', [switch]$Preload)
$more = @{
    # Hardware ray tracing (dakisback2's hwrt.rs): the title's own ray-traced light, no stand-in ambient light.
    VICTORY_HW_RT = '1'; VICTORY_AMBIENT = '0'
    # Our threads and the driver's on the processor die the title does not use, with 6 list translators
    # (after KyleS98/VIctory-Neo's VICTORY_OWN_CPUS). Measured on a Ryzen 9 5950X; on a one-die CPU leave both out.
    VICTORY_OTHER_LLC = '1'; VICTORY_THIN_THREADS = '6'
    # Guarded textures nothing wrote are hashed every 64th frame, not every 8th (see PROVENANCE.md).
    VICTORY_TEXTURE_HASH_EVERY = '64'
    # Prepare the next submission while the last is sent (PR #1066).
    VICTORY_SUBMIT_SPLIT = '1'; VICTORY_OFF_LINE = '1'
    # The title's write faults handled beside the guards (this tree's switches; if white screens appear, remove).
    VICTORY_FAULT_UNLOCKED = '1'; VICTORY_STORE_BESIDE = '1'; VICTORY_COPY_BESIDE = '1'
    # Texture streaming for cards over 12 GB (upstream PR #532's numbers), no slot eviction (pop-in over freezes).
    VICTORY_TEXSPK_PASS_MS = '16'; VICTORY_TEXTURE_CATCHUP = '1'; VICTORY_TEXTURE_STAGE_MS = '24'
    VICTORY_TEXTURE_ROOM_PERCENT = '90'; VICTORY_SLOT_EVICT = '0'
    # Pipelines: wait at most 30 ms for one, 12 makers at normal priority; the card not kept awake.
    VICTORY_PIPELINE_WAIT_MS = '30'; VICTORY_PIPELINE_LOWEST = '0'; VICTORY_PIPELINE_WORKERS = '12'; VICTORY_PIPELINE_SLOW = '0'
    VICTORY_CARD_AWAKE = '0'; VICTORY_PASSES_HOT = '1'; VICTORY_HELPER_PRIORITY = '1'
}
# Frames capped at 30: the title steps its world by at least 1/30 s a frame, so uncapped (play-foxhound's default) the
# game ran fast above 30 fps (1.7x at 50 fps indoors). Frames slower than that are not held back.
& (Join-Path $PSScriptRoot 'play-foxhound.ps1') -Exe $Exe -Build $Build -Fps 30 -More $more -Preload:$Preload -NoFrameGenReady
