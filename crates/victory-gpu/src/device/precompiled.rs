//! Device method 0x218: compute pipelines the title makes from the console's
//! precompiled form, made here from the container its shader archive holds
//! (`crate::archive`). Port of coolfox 77bc5d19 (itself after victory-fork's
//! `device.rs` of 2026-11-27), with its defaults.

use super::unknown_pipeline;
use crate::object::{E_NOTIMPL, HRESULT, Iid, This};

/// Device method 0x218: a compute pipeline from the console's precompiled
/// form, which the title calls (title+0x24800d5) as `(this, description,
/// interface id, out)`. The description is 96 bytes: the root signature,
/// two blocks (0x1c and 0x14 bytes), the program's native code (address,
/// length), its metadata (address, length), two addresses and a 64-bit
/// hash. The native code is a compile of its own and is not read: the
/// metadata's last entry names the program by the digest of the container
/// in the title's shader archive that holds it (`crate::archive`), and the
/// pipeline is made from that container as `create_compute` makes one
/// (which also leaves the root signature to the commands that bind it). A
/// program not found there fails as before (`unknown_pipeline`), and the
/// title goes without it; so does one [`precompiled_skipped`] leaves out
/// (the lighting passes that read the ray tracing's results, by default).
/// `VICTORY_PRECOMPILED=0`: none is made, as before.
///
/// Ported from victory-fork (its `device.rs`, 2026-11-27), with its
/// defaults and the reasons for them.
pub(super) extern "system" fn precompiled_compute(
    this: This,
    desc: *const u8,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    match compute_by_digest(desc as usize, iid, out) {
        Some(made) => made,
        None => unknown_pipeline::<0x218>(this, desc, iid, out),
    }
}

/// Whether device method 0x218 makes pipelines (`VICTORY_PRECOMPILED=0`:
/// none, as before).
fn precompiled_on() -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_PRECOMPILED").is_none_or(|v| v != "0"))
}

/// See [`precompiled_compute`]: the pipeline, or `None` if its program
/// cannot be found (the call then fails as before).
#[cfg(windows)]
fn compute_by_digest(desc: usize, iid: *const Iid, out: *mut This) -> Option<HRESULT> {
    use std::sync::atomic::{AtomicU32, Ordering};
    /// Made, not found, left out.
    static COUNTS: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];
    if !precompiled_on() {
        return None;
    }
    let mut bytes = [0u8; 12 * 8];
    if desc == 0 || !crate::host::read_into(desc as *const u8, &mut bytes) {
        return None;
    }
    let word = |i: usize| u64::from_le_bytes(bytes[8 * i..8 * i + 8].try_into().expect("8 bytes"));
    let (meta_at, meta_len) = (word(7), word(8));
    // Metadata seen: 0x118 to 0x1798 bytes at title addresses above 4 GiB.
    if !(1 << 32..1 << 47).contains(&meta_at) || !(0x20..=0x10_0000).contains(&meta_len) {
        return None;
    }
    let mut meta = vec![0u8; meta_len as usize];
    if !crate::host::read_into(meta_at as *const u8, &mut meta) {
        return None;
    }
    let digest = crate::archive::stage_digest(&meta);
    let name = digest.as_ref().and_then(crate::archive::name);
    if let Some(name) = name
        && precompiled_skipped(name)
    {
        let skipped = COUNTS[2].fetch_add(1, Ordering::Relaxed) + 1;
        if skipped.is_power_of_two() {
            tracing::info!(skipped, name, "a precompiled compute pipeline left out (VICTORY_PRECOMPILED_SKIP)");
        }
        if !out.is_null() {
            // SAFETY: the title's out pointer (a local of its own).
            unsafe { *out = std::ptr::null() };
        }
        return Some(E_NOTIMPL);
    }
    let container = digest.as_ref().and_then(crate::archive::container);
    let Some(container) = container else {
        let missing = COUNTS[1].fetch_add(1, Ordering::Relaxed) + 1;
        if missing.is_power_of_two() {
            tracing::warn!(
                missing,
                digest = ?digest.map(|d| d.iter().map(|b| format!("{b:02x}")).collect::<String>()),
                "a precompiled compute pipeline whose program is not in the shader archive: the title goes without it"
            );
        }
        return None;
    };
    let made = COUNTS[0].fetch_add(1, Ordering::Relaxed) + 1;
    if made.is_power_of_two() {
        tracing::info!(
            made,
            missing = COUNTS[1].load(Ordering::Relaxed),
            skipped = COUNTS[2].load(Ordering::Relaxed),
            "precompiled compute pipelines made from the shader archive's containers"
        );
    }
    let done = crate::pipeline::compute_of(&container, name, iid, out);
    // `VICTORY_PRECOMPILED_LIST=1`: every precompiled program made, by name,
    // once (to pick families for `VICTORY_PRECOMPILED_MUTE`).
    if std::env::var_os("VICTORY_PRECOMPILED_LIST").is_some_and(|v| v == "1")
        && let Some(name) = name
    {
        static LISTED: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);
        let mut listed = LISTED.lock().unwrap_or_else(|e| e.into_inner());
        if listed.get_or_insert_with(Default::default).insert(name.to_owned()) {
            tracing::info!(name, "precompiled compute pipeline made (VICTORY_PRECOMPILED_LIST)");
        }
    }
    if let Some(name) = name
        && precompiled_muted(name)
        && !out.is_null()
    {
        // SAFETY: `compute_of` wrote the title's out pointer (null on failure).
        let made = unsafe { *out };
        if !made.is_null() {
            crate::pipeline::mute(made);
            // (a thousand of them by default: the first, then every doubling)
            static MUTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let muted = MUTED.fetch_add(1, Ordering::Relaxed) + 1;
            if muted.is_power_of_two() {
                tracing::info!(name, muted, "a precompiled compute pipeline made, its dispatches dropped (VICTORY_PRECOMPILED_MUTE)");
            }
        }
    }
    Some(done)
}

#[cfg(not(windows))]
fn compute_by_digest(_: usize, _: *const Iid, _: *mut This) -> Option<HRESULT> {
    let _ = precompiled_on;
    None
}

/// Whether the title's rays have structures to walk: the structure builder
/// is asked for (`VICTORY_BVH_BUILDER=1`) or hardware ray tracing is
/// (`VICTORY_HW_RT=1`, `crate::hwrt`), as `pipeline::make`'s `left_out` asks.
fn rays_wanted() -> bool {
    #[cfg(windows)]
    return crate::pipeline::builder_wanted();
    #[cfg(not(windows))]
    false
}

/// Whether the precompiled compute program called `name` is made but never
/// run: its name holds one of the comma-separated texts of
/// `VICTORY_PRECOMPILED_MUTE`. Unlike [`precompiled_skipped`], the title
/// gets its pipeline: one that uses the pipeline it asked for (the ray
/// tracing's resolve, once structures are built) dies on a null one
/// (title+0x4f28e0f, the fork's run 33). To find which pass draws what.
///
/// Without the switch: [`PRECOMPILED_MUTE`] as a Series S while no rays run.
#[cfg_attr(not(windows), allow(dead_code))]
fn precompiled_muted(name: &str) -> bool {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let series_s = crate::console::current() == crate::console::Console::SeriesS;
        let list = mute_list(std::env::var("VICTORY_PRECOMPILED_MUTE").ok().as_deref(), rays_wanted(), series_s);
        tracing::info!(?list, "precompiled compute pipelines made and never run, by a part of their name (VICTORY_PRECOMPILED_MUTE)");
        list
    });
    list.iter().any(|text| name.contains(text.as_str()))
}

/// Made and never run by default as a Series S while no rays run: each
/// material's `CS_RaytracingResolve`, which shades the hits of rays. Run
/// without the structures the rays walk, two of them lost the device to a
/// hang (below). Left out, the title found no pipeline where it looks for
/// one: as a Series X without rays it never looks; with rays it died on the
/// null one (the fork's run 33), and as a Series S it died half a minute
/// into the world on whatever its memory held there (`title+0x4f28df1`,
/// runs 49 and 57: the same walk over a material's pipelines).
/// As a Series X they are left out instead ([`skip_list`]): run 77 left
/// them out and showed people's faces with their colour, and run 79, with
/// them made and never run, died in the title's code at frame 1,777 before
/// any face. As a Series S people's skin stays black either way (runs 61
/// to 78): the title takes the colour of skin from elsewhere there.
/// (Here a made `CS_RaytracingResolve` is also left out on the host
/// without the structure builder, `pipeline::make`'s `left_out`.)
const PRECOMPILED_MUTE: &[&str] = &["RaytracingResolve"];

/// The texts [`precompiled_muted`] looks for, from the switch's value (set
/// and empty: none); `rays`: the rays have structures to walk
/// ([`rays_wanted`]), and what shades their hits runs; `series_s`: the
/// console is a Series S.
fn mute_list(value: Option<&str>, rays: bool, series_s: bool) -> Vec<String> {
    match value {
        Some(v) => v.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect(),
        None if rays || !series_s => Vec::new(),
        None => PRECOMPILED_MUTE.iter().map(|&t| t.to_owned()).collect(),
    }
}

/// Programs [`precompiled_compute`] leaves out by default: those that read
/// what the title's ray tracing makes. The lighting passes, made with ray
/// tracing off, wrote no light where the title, going without them, kept its
/// ambient light: in the first room the people came out as black shapes
/// (with them) instead of lit (without). Each material's
/// `CS_RaytracingResolve` (a thousand of them) shades the hits of rays that
/// were never traced: the one run that met two of them (a ped material, at
/// frame 2,187) lost the device to a hang five seconds after their first
/// dispatch, and no run without them did. They are left out as a Series X
/// while no rays run ([`HIT_SHADING`]); as a Series S they are made and never
/// run ([`PRECOMPILED_MUTE`]): the title looks for their pipelines there.
/// shortcut: they are left out until the ray tracing they read runs.
/// (With rays too: made from the archive they drew white specks over the
/// picture in coolfox's runs; `VICTORY_PRECOMPILED_SKIP=` with nothing
/// after it makes them.)
const PRECOMPILED_SKIP: &[&str] = &["ambient_map", "indirect_diffuse_lighting"];

/// The shading of rays' hits, left out by default as a Series X while no
/// rays run (see [`PRECOMPILED_MUTE`] for why, and for the Series S).
const HIT_SHADING: &str = "RaytracingResolve";

/// What is left out by default while the stand-in for the indirect light
/// is on (`crate::ambient`, `VICTORY_AMBIENT`, and no rays run): nothing
/// but the hit shading as a Series X ([`HIT_SHADING`]). The lighting passes
/// are made then, since the stand-in replaces what their resolve leaves
/// (the black shapes above) right after the resolve: without the resolve's
/// pipeline there is nothing to follow.
const PRECOMPILED_SKIP_LIT: &[&str] = &[];

/// Whether the stand-in for the indirect light is on. Not asked while rays
/// are wanted (`ambient::on` would then wait for the structure builder's
/// programs, on the title's thread): it is off then by default.
fn ambient_on(rays: bool) -> bool {
    #[cfg(windows)]
    return !rays && crate::ambient::on();
    #[cfg(not(windows))]
    {
        let _ = rays;
        false
    }
}

/// Whether the precompiled compute program called `name` (its record's
/// name in the shader archive) is left out: its name holds one of the
/// comma-separated texts of `VICTORY_PRECOMPILED_SKIP` (set and empty: none
/// is left out), else one of [`PRECOMPILED_SKIP`], or of
/// [`PRECOMPILED_SKIP_LIT`] while the stand-in for the indirect light is on.
#[cfg_attr(not(windows), allow(dead_code))]
fn precompiled_skipped(name: &str) -> bool {
    use std::sync::OnceLock;
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let rays = rays_wanted();
        let series_s = crate::console::current() == crate::console::Console::SeriesS;
        let list = skip_list(std::env::var("VICTORY_PRECOMPILED_SKIP").ok().as_deref(), ambient_on(rays), rays, series_s);
        tracing::info!(?list, "precompiled compute pipelines left out, by a part of their name (VICTORY_PRECOMPILED_SKIP)");
        list
    });
    list.iter().any(|text| name.contains(text.as_str()))
}

/// The texts [`precompiled_skipped`] looks for, from the switch's value;
/// `lit`: the stand-in for the indirect light is on; `rays`: the rays have
/// structures to walk ([`rays_wanted`]); `series_s`: the console is a
/// Series S.
fn skip_list(value: Option<&str>, lit: bool, rays: bool, series_s: bool) -> Vec<String> {
    match value {
        Some(v) => v.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect(),
        None => {
            let default = if lit { PRECOMPILED_SKIP_LIT } else { PRECOMPILED_SKIP };
            let mut list: Vec<String> = default.iter().map(|&t| t.to_owned()).collect();
            if !rays && !series_s {
                list.push(HIT_SHADING.to_owned());
            }
            list
        }
    }
}

#[cfg(test)]
mod precompiled_tests {
    use super::{mute_list, skip_list};

    /// The shading of rays' hits is made and never run while no rays run,
    /// and runs once the structure builder is asked for; the user's own
    /// list is taken as it is.
    #[test]
    fn the_hit_shading_is_made_and_never_run_while_no_rays_run() {
        let muted = |list: &[String], name: &str| list.iter().any(|t| name.contains(t.as_str()));
        let name = "ped_standard_animal:CS_RaytracingResolve_b1139868_Wrapped";
        assert!(muted(&mute_list(None, false, true), name), "a Series S without rays");
        assert!(!muted(&mute_list(None, false, false), name), "a Series X leaves it out instead");
        assert!(!muted(&mute_list(None, true, true), name));
        assert!(mute_list(Some(""), false, true).is_empty(), "set and empty: nothing is muted");
        assert_eq!(mute_list(Some("ambient_map, x"), true, false), ["ambient_map", "x"]);
    }

    #[test]
    fn the_skip_list_defaults_to_the_lighting_passes_and_can_be_replaced() {
        let default = skip_list(None, false, true, false);
        let skipped = |list: &[String], name: &str| list.iter().any(|t| name.contains(t.as_str()));
        assert!(skipped(&default, "ambient_map:CS_AmbientMapUpdate_0011aabb_Wrapped"));
        assert!(skipped(&default, "indirect_diffuse_lighting:CS_Gather_0011aabb_Wrapped"));
        // (with rays the hit shading runs; as a Series S it is made and never run)
        assert!(!skipped(&default, "ped_standard_animal:CS_RaytracingResolve_b1139868_Wrapped"));
        assert!(!skipped(&skip_list(None, true, false, true), "ped_standard_animal:CS_RaytracingResolve_b1139868_Wrapped"));
        assert!(!skipped(&default, "alphaResolve:CS_AlphaResolve_0011aabb_Wrapped"));

        let own = skip_list(Some(" alphaResolve , ,bvh_skinning"), false, false, false);
        assert_eq!(own, ["alphaResolve", "bvh_skinning"]);
        assert!(skipped(&own, "alphaResolve:CS_AlphaResolve_0011aabb_Wrapped"));
        assert!(!skipped(&own, "ambient_map:CS_AmbientMapUpdate_0011aabb_Wrapped"));

        assert!(skip_list(Some(""), false, false, false).is_empty(), "set and empty: nothing is left out");
    }

    /// The default here (no `VICTORY_AMBIENT`, no rays, a Series X): the
    /// lighting passes and the hit shading are left out.
    #[test]
    fn the_default_as_a_series_x_without_rays_leaves_out_lighting_and_hit_shading() {
        assert_eq!(skip_list(None, false, false, false), ["ambient_map", "indirect_diffuse_lighting", "RaytracingResolve"]);
    }

    /// With the stand-in for the indirect light on, the lighting passes are
    /// made (the light follows their resolve) and nothing else is left out.
    /// A list of the user's own is taken as it is either way.
    #[test]
    fn with_the_ambient_light_on_only_the_hit_shading_is_left_out_as_a_series_x() {
        assert_eq!(skip_list(None, true, false, false), ["RaytracingResolve"]);
        assert!(skip_list(None, true, false, true).is_empty(), "a Series S makes it and never runs it");
        assert_eq!(skip_list(Some("ambient_map"), true, false, false), ["ambient_map"]);
    }
}
