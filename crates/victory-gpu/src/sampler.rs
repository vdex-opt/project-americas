//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        let aniso = self.mag >= 2 || self.min >= 2;
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        let min_lod = finite_lod(self.min_lod, 0.0);
        // Without a mip filter the console clamps sampling to `min_lod`.
        let max_lod = if self.mip == 0 {
            min_lod
        } else {
            finite_lod(self.max_lod, min_lod).max(min_lod)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: address_mode(self.address[0]),
            AddressV: address_mode(self.address[1]),
            AddressW: address_mode(self.address[2]),
            MipLODBias: if self.bias.is_nan() {
                0.0
            } else {
                self.bias
                    .clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
            },
            MaxAnisotropy: if aniso {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ComparisonFunc: if reduction == 1 {
                D3D12_COMPARISON_FUNC(self.compare as i32)
            } else {
                D3D12_COMPARISON_FUNC_NEVER
            },
            BorderColor: self.border,
            MinLOD: min_lod,
            MaxLOD: max_lod,
        }
    }
}

/// Maps a console address mode (`1..=5`) to host D3D12, falling back to `CLAMP`.
fn address_mode(mode: u32) -> D3D12_TEXTURE_ADDRESS_MODE {
    match mode {
        1..=5 => D3D12_TEXTURE_ADDRESS_MODE(mode as i32),
        _ => D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
    }
}

/// Sanitizes an LOD bound for D3D12, substituting `fallback` for `NaN` and clamping infinities.
fn finite_lod(value: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(-D3D12_FLOAT32_MAX, D3D12_FLOAT32_MAX)
    }
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    console_with(words, secondary_bias_on())
}

/// Whether the description's secondary LOD bias is added to its LOD bias
/// (`VICTORY_MIP_BIAS_TITLE=1`; off by default: only the LOD bias counts, as
/// before). The title puts its own bias for a scene smaller than the output
/// there when its FidelityFX path upscales (the path DLSS takes the place
/// of): FidelityFX's log2(scene / output) - 1, which is -1.585 at DLSS
/// Quality and -1 at DLAA on its samplers with levels (run logs b19_q and
/// b19_dlaa of 2026-11-28, word 12 of the samplers logged 45 to 48). Without
/// the switch those textures are sampled that much coarser than the title
/// asks; with it, as sharp as the title asks of FidelityFX, which is one
/// level sharper than NVIDIA's guidance for DLSS (`VICTORY_MIP_BIAS=auto`).
fn secondary_bias_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var_os("VICTORY_MIP_BIAS_TITLE").is_some_and(|v| v == "1");
        if on {
            tracing::info!("the title's secondary LOD bias is added to its samplers' LOD bias (VICTORY_MIP_BIAS_TITLE=1)");
        }
        on
    })
}

/// [`console`], with the secondary LOD bias (word 12; the hardware's field
/// holds -2 to 2) added to the LOD bias or not.
fn console_with(words: &[u32; 27], secondary: bool) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    let second = if secondary && f(12).is_finite() { f(12).clamp(-2.0, 2.0) } else { 0.0 };
    let mut key = [0u32; 16];
    key.copy_from_slice(&words[1..17]);
    note(
        "console sampler description (words 1-16: filters, mode, addressing, LOD, bias, anisotropy, its bias and threshold, comparison)",
        key,
    );
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: f(11) + second,
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

/// What the user asked of the title's samplers: a lowest anisotropy and
/// an extra LOD bias. Port of coolfox 9a4cd5be (and be9207a3's `auto`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tuning {
    /// `VICTORY_ANISOTROPY` (2 to 16; 0 or unset: the title's own). An
    /// anisotropic sampler filters with at least this many samples, and a
    /// trilinear one becomes anisotropic with this many.
    anisotropy: u32,
    /// `VICTORY_MIP_BIAS` (-2 to 2; unset: 0). Added to the LOD bias of
    /// every sampler with levels that filters plainly; below 0 is sharper.
    bias: f32,
}

impl Tuning {
    fn parse(anisotropy: Option<&str>, bias: Option<&str>) -> Tuning {
        let anisotropy = anisotropy.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
        let anisotropy = if anisotropy >= 2 { anisotropy.min(16) } else { 0 };
        let bias = bias.and_then(|v| v.trim().parse::<f32>().ok()).filter(|b| b.is_finite()).unwrap_or(0.0);
        Tuning { anisotropy, bias: bias.clamp(-2.0, 2.0) }
    }

    fn is_plain(&self) -> bool {
        self.anisotropy == 0 && self.bias == 0.0
    }

    /// Applies the tuning to a sampler of `filter` with the anisotropy
    /// `max_anisotropy`, the bias `bias` and the LOD range
    /// `min_lod..=max_lod`. Comparison, minimum and maximum samplers, and
    /// samplers of one level, are left as they are.
    fn apply(&self, filter: &mut u32, max_anisotropy: &mut u32, bias: &mut f32, min_lod: f32, max_lod: f32) {
        const ANISOTROPIC: u32 = 0x55;
        const ANISOTROPIC_POINT_MIP: u32 = 0x54;
        const TRILINEAR: u32 = 0x15;
        let reduction = *filter >> 7 & 3;
        if self.is_plain() || reduction != 0 || max_lod <= min_lod || max_lod.is_nan() || min_lod.is_nan() {
            return;
        }
        let kind = *filter & 0x7F;
        if self.anisotropy >= 2 {
            if kind == ANISOTROPIC || kind == ANISOTROPIC_POINT_MIP {
                *max_anisotropy = (*max_anisotropy).max(self.anisotropy);
            } else if kind == TRILINEAR {
                *filter = *filter & !0x7F | ANISOTROPIC;
                *max_anisotropy = self.anisotropy;
            }
        }
        if self.bias != 0.0 {
            *bias = (*bias + self.bias).clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX);
        }
    }
}

/// `VICTORY_MIP_BIAS=auto`: with DLSS on (`dlss`, `VICTORY_DLSS=1`), the
/// scene is drawn at a share of the output's width (`mode`,
/// `VICTORY_DLSS_MODE`) and its textures pick levels for that size: log2 of
/// the share sharpens them back to the output's (quality -0.58, balanced
/// -0.79, performance -1, ultra performance -1.58); 0 for DLAA or without
/// DLSS.
fn dlss_bias(dlss: bool, mode: Option<&str>) -> f32 {
    if !dlss {
        return 0.0;
    }
    let share: f32 = match mode.unwrap_or_default().trim().to_ascii_lowercase().replace(['-', '_'], "").as_str() {
        "quality" => 2.0 / 3.0,
        "balanced" => 0.58,
        "performance" => 0.5,
        "ultraperformance" => 1.0 / 3.0,
        _ => 1.0,
    };
    share.log2()
}

fn tuning() -> Tuning {
    static TUNING: std::sync::OnceLock<Tuning> = std::sync::OnceLock::new();
    *TUNING.get_or_init(|| {
        let bias = std::env::var("VICTORY_MIP_BIAS").ok();
        let bias = match bias.as_deref().map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("auto") => Some(
                dlss_bias(
                    std::env::var_os("VICTORY_DLSS").is_some_and(|v| v == "1"),
                    std::env::var("VICTORY_DLSS_MODE").ok().as_deref(),
                )
                .to_string(),
            ),
            _ => bias,
        };
        let t = Tuning::parse(std::env::var("VICTORY_ANISOTROPY").ok().as_deref(), bias.as_deref());
        if !t.is_plain() {
            tracing::info!(
                anisotropy = t.anisotropy,
                bias = t.bias,
                static_samplers = tune_static_samplers(),
                "the title's samplers are tuned (VICTORY_ANISOTROPY, VICTORY_MIP_BIAS, VICTORY_ANISOTROPY_STATIC)"
            );
        }
        t
    })
}

/// Whether the samplers in shader code are tuned too
/// (`VICTORY_ANISOTROPY_STATIC=1`). They are part of the root signatures,
/// so the driver's stored pipelines no longer match and are made again
/// once.
pub(crate) fn tune_static_samplers() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_ANISOTROPY_STATIC").is_some_and(|v| v == "1"))
}

/// A sampler the host makes for a slot, tuned as the user asked.
pub(crate) fn tune(desc: &mut D3D12_SAMPLER_DESC) {
    let mut key = [0u32; 16];
    key[..7].copy_from_slice(&[
        desc.Filter.0 as u32,
        desc.MaxAnisotropy,
        desc.MipLODBias.to_bits(),
        desc.MinLOD.to_bits(),
        desc.MaxLOD.to_bits(),
        desc.AddressU.0 as u32,
        desc.AddressV.0 as u32,
    ]);
    note("host sampler (filter, anisotropy, bias, minimum and maximum LOD, addressing)", key);
    let mut filter = desc.Filter.0 as u32;
    tuning().apply(&mut filter, &mut desc.MaxAnisotropy, &mut desc.MipLODBias, desc.MinLOD, desc.MaxLOD);
    desc.Filter = D3D12_FILTER(filter as i32);
}

/// A sampler in shader code (its filter as the host has it), tuned as the
/// user asked when `VICTORY_ANISOTROPY_STATIC=1`.
pub(crate) fn tune_static(filter: &mut u32, max_anisotropy: &mut u32, bias: &mut f32, min_lod: f32, max_lod: f32) {
    if tune_static_samplers() {
        tuning().apply(filter, max_anisotropy, bias, min_lod, max_lod);
    }
}

/// Each distinct sampler once, for the log (the first 48 of all kinds):
/// what the title asks for on this console.
fn note(kind: &'static str, key: [u32; 16]) {
    static SEEN: std::sync::Mutex<Vec<(&'static str, [u32; 16])>> = std::sync::Mutex::new(Vec::new());
    static FULL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if FULL.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.contains(&(kind, key)) {
        return;
    }
    seen.push((kind, key));
    if seen.len() >= 48 {
        FULL.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let n = seen.len();
    drop(seen);
    tracing::info!(n, words = ?key, "{kind}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuning_raises_anisotropy_and_upgrades_trilinear_only() {
        let t = Tuning::parse(Some("16"), Some("-0.5"));
        assert_eq!(t, Tuning { anisotropy: 16, bias: -0.5 });
        let run = |filter: u32, aniso: u32, min: f32, max: f32| {
            let (mut f, mut a, mut b) = (filter, aniso, 0.25f32);
            t.apply(&mut f, &mut a, &mut b, min, max);
            (f, a, b)
        };
        // Anisotropic 4x becomes 16x.
        assert_eq!(run(0x55, 4, 0.0, 13.0), (0x55, 16, -0.25));
        assert_eq!(run(0x54, 2, 0.0, 13.0), (0x54, 16, -0.25));
        // Trilinear becomes anisotropic.
        assert_eq!(run(0x15, 1, 0.0, 13.0), (0x55, 16, -0.25));
        // Bilinear with point mips keeps its filter (anisotropic point mips are optional).
        assert_eq!(run(0x14, 1, 0.0, 13.0), (0x14, 1, -0.25));
        // One level, comparison, minimum: untouched.
        assert_eq!(run(0x15, 1, 0.0, 0.0), (0x15, 1, 0.25));
        assert_eq!(run(0x95, 1, 0.0, 13.0), (0x95, 1, 0.25));
        assert_eq!(run(0x155, 4, 0.0, 13.0), (0x155, 4, 0.25));
        // Unset or out of range: the title's own.
        assert!(Tuning::parse(None, None).is_plain());
        assert!(Tuning::parse(Some("1"), Some("nan")).is_plain());
        assert_eq!(Tuning::parse(Some("64"), Some("-9")), Tuning { anisotropy: 16, bias: -2.0 });
        let plain = Tuning::parse(Some("0"), None);
        let (mut f, mut a, mut b) = (0x15, 1, 0.0);
        plain.apply(&mut f, &mut a, &mut b, 0.0, 13.0);
        assert_eq!((f, a, b), (0x15, 1, 0.0));
    }

    /// `VICTORY_MIP_BIAS` alone: the bias is added and nothing else of the
    /// sampler changes; `auto` is log2 of the DLSS mode's share of the output.
    #[test]
    fn the_bias_alone_is_added_and_auto_follows_the_dlss_mode() {
        let t = Tuning::parse(None, Some(" 0.75 "));
        assert_eq!(t, Tuning { anisotropy: 0, bias: 0.75 });
        for (filter, aniso) in [(0x55, 4), (0x15, 1), (0x14, 1), (0x0, 1)] {
            let (mut f, mut a, mut b) = (filter, aniso, -1.5f32);
            t.apply(&mut f, &mut a, &mut b, 0.0, 12.0);
            assert_eq!((f, a, b), (filter, aniso, -0.75));
        }
        // The host's bounds hold.
        let (mut f, mut a, mut b) = (0x15, 1, 15.5f32);
        Tuning::parse(None, Some("2")).apply(&mut f, &mut a, &mut b, 0.0, 12.0);
        assert_eq!(b, D3D12_MIP_LOD_BIAS_MAX);

        assert!((dlss_bias(true, Some("quality")) + 0.585).abs() < 1e-3);
        assert!((dlss_bias(true, Some("Balanced")) + 0.786).abs() < 1e-3);
        assert_eq!(dlss_bias(true, Some("performance")), -1.0);
        assert!((dlss_bias(true, Some("ultra-performance")) + 1.585).abs() < 1e-3);
        assert_eq!(dlss_bias(true, Some("dlaa")), 0.0);
        assert_eq!(dlss_bias(true, None), 0.0);
        assert_eq!(dlss_bias(false, Some("quality")), 0.0);
    }

    /// The title's own bias at a render scale is in the secondary LOD bias
    /// (the words of sampler 45 of run b19_q, DLSS Quality: -1.585): dropped
    /// by default, added with `VICTORY_MIP_BIAS_TITLE=1`.
    #[test]
    fn the_secondary_bias_is_added_only_when_asked_for() {
        let mut w = [0u32; 27];
        // Words 1 to 16 as logged: trilinear, clamped, levels 0 to 12.
        w[1..17].copy_from_slice(&[1, 1, 2, 2, 0, 3, 3, 3, 0, 1094713344, 0, 3217748613, 1, 0, 0, 1]);
        assert_eq!(console_with(&w, false).MipLODBias, 0.0);
        let d = console_with(&w, true);
        assert!((d.MipLODBias + 1.585).abs() < 1e-3, "{}", d.MipLODBias);
        assert_eq!((d.Filter.0, d.MinLOD, d.MaxLOD), (0x15, 0.0, 12.0));
        // DLAA's: -1. It adds to a bias of the sampler's own.
        w[12] = (-1.0f32).to_bits();
        w[11] = 0.25f32.to_bits();
        assert_eq!(console_with(&w, true).MipLODBias, -0.75);
        assert_eq!(console_with(&w, false).MipLODBias, 0.25);
        // Not a number, or past the field's range: nothing, or its bound.
        w[12] = f32::NAN.to_bits();
        assert_eq!(console_with(&w, true).MipLODBias, 0.25);
        w[12] = (-9.0f32).to_bits();
        assert_eq!(console_with(&w, true).MipLODBias, -1.75);
    }

    #[test]
    fn console_descriptions_decode() {
        let mut w = [0u32; 27];
        w[1] = 1; // bilinear magnification
        w[2] = 0; // point minification
        w[3] = 2; // linear mips
        w[6..9].copy_from_slice(&[3, 3, 3]);
        w[10] = 1000.0f32.to_bits();
        let d = console(&w);
        assert_eq!(d.Filter.0, 0x5, "min point, mag and mip linear");
        assert_eq!(d.AddressW, D3D12_TEXTURE_ADDRESS_MODE_CLAMP);
        assert_eq!(d.MaxLOD, 1000.0);
        // A less-or-equal test makes a comparison sampler; never does not.
        w[16] = 4;
        assert_eq!(console(&w).Filter.0, 0x85);
        assert_eq!(console(&w).ComparisonFunc, D3D12_COMPARISON_FUNC_LESS_EQUAL);
        w[16] = 1;
        assert_eq!(console(&w).Filter.0, 0x5);
    }

    #[test]
    fn mip_none_clamps_to_min_lod_and_inverted_lod_range_clamps() {
        let mut w = [0u32; 27];
        w[3] = 0; // mip none
        w[9] = 3.0f32.to_bits();
        w[10] = 8.0f32.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (3.0, 3.0));

        w[9] = f32::NAN.to_bits();
        w[10] = 8.0f32.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (0.0, 0.0));

        w[9] = f32::INFINITY.to_bits();
        w[10] = 8.0f32.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (D3D12_FLOAT32_MAX, D3D12_FLOAT32_MAX));

        w[3] = 2; // linear mips
        w[9] = 4.0f32.to_bits();
        w[10] = 1.0f32.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (4.0, 4.0));

        w[9] = f32::NAN.to_bits();
        w[10] = f32::INFINITY.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (0.0, D3D12_FLOAT32_MAX));

        w[9] = 2.5f32.to_bits();
        w[10] = f32::NAN.to_bits();
        let d = console(&w);
        assert_eq!((d.MinLOD, d.MaxLOD), (2.5, 2.5));

        w[9] = f32::NEG_INFINITY.to_bits();
        w[10] = f32::NEG_INFINITY.to_bits();
        let d = console(&w);
        assert_eq!(
            (d.MinLOD, d.MaxLOD),
            (-D3D12_FLOAT32_MAX, -D3D12_FLOAT32_MAX)
        );
    }

    #[test]
    fn bias_address_and_comparison_stay_in_host_bounds() {
        let mut w = [0u32; 27];
        w[6..9].copy_from_slice(&[0, 6, 3]);
        w[11] = 24.0f32.to_bits();
        w[16] = 99;
        let d = console(&w);
        assert_eq!(d.MipLODBias, D3D12_MIP_LOD_BIAS_MAX);
        assert_eq!(
            [d.AddressU, d.AddressV, d.AddressW],
            [D3D12_TEXTURE_ADDRESS_MODE_CLAMP; 3]
        );
        assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_NEVER);

        w[11] = (-24.0f32).to_bits();
        w[5] = 1; // minimum reduction
        w[16] = 4; // less-or-equal, ignored when reduction != 1
        let d = console(&w);
        assert_eq!(d.MipLODBias, D3D12_MIP_LOD_BIAS_MIN);
        assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_NEVER);

        w[11] = f32::NAN.to_bits();
        w[5] = 0; // plain mode, reduction == 1 from compare == 4
        w[6..9].copy_from_slice(&[1, 4, 5]);
        w[16] = 4;
        let d = console(&w);
        assert_eq!(d.MipLODBias, 0.0);
        assert_eq!(
            [d.AddressU, d.AddressV, d.AddressW],
            [
                D3D12_TEXTURE_ADDRESS_MODE_WRAP,
                D3D12_TEXTURE_ADDRESS_MODE_BORDER,
                D3D12_TEXTURE_ADDRESS_MODE_MIRROR_ONCE,
            ]
        );
        assert_eq!(d.ComparisonFunc, D3D12_COMPARISON_FUNC_LESS_EQUAL);
    }
}
