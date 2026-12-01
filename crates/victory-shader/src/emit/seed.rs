//! LDS a compute program seeds from one lane, seeded for the whole group first.
//!
//! `water_shading:CS_TransmissionVolumetrics*` (and programs built the same way) seed two LDS
//! dwords from one lane only, after per-lane early-outs: `v_cmpx_eq_u32 exec, 0, v<tid>`, then
//! `ds_write2_b32` of 0 and -1 at LDS 0 (the start of an LDS max and min of keys the lanes
//! left take next), then `s_mov_b64 exec` back. Where that lane has left already (the tile's
//! first pixel is not water: at shores, boats and bridges), no lane seeds, and the max and min
//! start from what the group before left in LDS. On the console that is mostly the tile before
//! of the same dispatch; on an NVIDIA card it is anything a group of any program left there,
//! and the whole tile comes out dark. [`seed`] puts the same two writes first in the program,
//! for every thread, before a group barrier: where the lane seeds, it writes what is there
//! already. (`VICTORY_LDS_SEED=0`: not.)

use crate::native::{HwStage, NativeProgram, StageIo};

const S_WAITCNT_LGKM0: u32 = 0xBF8C_C07F;
const S_BARRIER: u32 = 0xBF8A_0000;
/// `ds_write2_b32` with offset0 0, offset1 1 (the first word).
const DS_WRITE2_0_1: u32 = 0xD838_0100;

fn word(code: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(code[4 * i..4 * i + 4].try_into().unwrap())
}

/// `v_mov_b32 v<n>, <src0>`: `n` where `w` is one with that inline constant.
fn v_mov(w: u32, src0: u32) -> Option<u32> {
    ((w & !(0xFF << 17)) == (0x7E00_0200 | src0)).then_some((w >> 17) & 0xFF)
}

/// `v_cmpx_eq_u32 exec, 0, v<n>` (VOPC, src0 inline 0): `n`.
fn cmpx_eq_zero(w: u32) -> Option<u32> {
    ((w & !(0xFF << 9)) == 0x7DA4_0080).then_some((w >> 9) & 0xFF)
}

/// `s_mov_b64 exec, s[n:n+1]`.
fn restores_exec(w: u32) -> bool {
    w & 0xFFFF_FF00 == 0xBEFE_0400
}

/// The registers (address and 0, -1) of a one-lane seed of LDS dwords 0 and 1, if the
/// program has one: `v_cmpx_eq_u32 exec, 0, v<t>` at most 4 instructions before a
/// `ds_write2_b32 vX, vX, vY offset1:1`, `vX` = 0 and `vY` = -1 set between them, and exec
/// restored right after.
pub(crate) fn find(code: &[u8]) -> Option<(u32, u32)> {
    let n = code.len() / 4;
    for i in 1..n.saturating_sub(2) {
        if word(code, i) != DS_WRITE2_0_1 || !restores_exec(word(code, i + 2)) {
            continue;
        }
        let w1 = word(code, i + 1);
        let (addr, data0, data1, vdst) = (w1 & 0xFF, (w1 >> 8) & 0xFF, (w1 >> 16) & 0xFF, w1 >> 24);
        if addr != data0 || vdst != 0 {
            continue;
        }
        let (mut zero, mut ones, mut cmpx) = (false, false, false);
        for j in i.saturating_sub(5)..i {
            let w = word(code, j);
            zero |= v_mov(w, 0x80) == Some(addr);
            ones |= v_mov(w, 0xC1) == Some(data1);
            cmpx |= cmpx_eq_zero(w).is_some();
        }
        if zero && ones && cmpx {
            return Some((addr, data1));
        }
    }
    None
}

/// Whether [`seed`] is on (`VICTORY_LDS_SEED=0`: off).
fn on() -> bool {
    std::env::var_os("VICTORY_LDS_SEED").is_none_or(|v| v != "0")
}

/// `native` with the seed [`find`] finds put first for the whole group, followed by a group
/// barrier; unchanged if it has none, is not a compute program, or the registers are among
/// the thread ids the program starts with (v0-v2).
pub(crate) fn seed(native: &NativeProgram) -> Option<NativeProgram> {
    if !on() || native.stage != HwStage::Cs || !matches!(native.io, StageIo::Cs(_)) {
        return None;
    }
    let (addr, ones) = find(&native.code)?;
    if addr < 3 || ones < 3 {
        return None;
    }
    let first = [
        0x7E00_0280 | addr << 17, // v_mov_b32 vX, 0
        0x7E00_02C1 | ones << 17, // v_mov_b32 vY, -1
        DS_WRITE2_0_1,
        addr | addr << 8 | ones << 16, // ds_write2_b32 vX, vX, vY offset1:1
        S_WAITCNT_LGKM0,
        S_BARRIER,
    ];
    let mut out = native.clone();
    out.code = first.iter().flat_map(|w| w.to_le_bytes()).chain(native.code.iter().copied()).collect();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// The seed as `CS_TransmissionVolumetrics_Tiled` has it (0x21c-0x238).
    const TILED: [u32; 8] = [
        0x3826_0101, // v_or_b32 v19, v1, v0
        0xBE8A_047E, // s_mov_b64 s[10:11], exec
        0x7DA4_2680, // v_cmpx_eq_u32 exec, 0, v19
        0x7E26_0280, // v_mov_b32 v19, 0
        0x7E28_02C1, // v_mov_b32 v20, -1
        0xD838_0100,
        0x0014_1313, // ds_write2_b32 v19, v19, v20 offset1:1
        0xBEFE_040A, // s_mov_b64 exec, s[10:11]
    ];

    #[test]
    fn the_water_programs_seed_is_found() {
        assert_eq!(find(&bytes(&TILED)), Some((19, 20)));
        // (the order of the test shape: the address set before the v_cmpx)
        let shape = [
            0x7E2C_0280, // v_mov_b32 v22, 0
            0xBE8C_047E, // s_mov_b64 s[12:13], exec
            0x7DA4_0080, // v_cmpx_eq_u32 exec, 0, v0
            0x7E28_02C1, // v_mov_b32 v20, -1
            0xD838_0100,
            0x0014_1616, // ds_write2_b32 v22, v22, v20 offset1:1
            0xBEFE_040C, // s_mov_b64 exec, s[12:13]
        ];
        assert_eq!(find(&bytes(&shape)), Some((22, 20)));
    }

    #[test]
    fn the_seed_is_put_first_for_every_thread_before_a_barrier() {
        use crate::native::ComputeIo;
        let mut code = bytes(&TILED);
        code.extend(0xBF81_0000_u32.to_le_bytes()); // s_endpgm
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 24,
            layout: Vec::new(),
            used: Vec::new(),
            io: StageIo::Cs(ComputeIo { rsrc2: 0, threads: [8, 8, 1] }),
            code,
        };
        let seeded = seed(&native).expect("the seed is found");
        let first: Vec<u32> = (0..6).map(|i| word(&seeded.code, i)).collect();
        assert_eq!(
            first,
            [
                0x7E26_0280, // v_mov_b32 v19, 0
                0x7E28_02C1, // v_mov_b32 v20, -1
                0xD838_0100,
                0x0014_1313, // ds_write2_b32 v19, v19, v20 offset1:1
                0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
                0xBF8A_0000, // s_barrier
            ]
        );
        // the program follows as it was (its branches are relative)
        assert_eq!(&seeded.code[24..], &native.code[..]);
        // and is still code the translator reads
        crate::ir::build(&seeded.code, seeded.wave64, seeded.vgprs).expect("ir::build");
        // a program of another stage is left as it is
        let mut vs = native.clone();
        vs.stage = HwStage::Vs;
        assert!(seed(&vs).is_none());
    }

    #[test]
    fn other_writes_are_no_seed() {
        // exec not restored after it
        let mut w = TILED;
        w[7] = 0xBF8C_C07F;
        assert_eq!(find(&bytes(&w)), None);
        // the second value not -1
        let mut w = TILED;
        w[4] = 0x7E28_0280;
        assert_eq!(find(&bytes(&w)), None);
        // every lane writes (no v_cmpx)
        let mut w = TILED;
        w[2] = 0xBF80_0000;
        assert_eq!(find(&bytes(&w)), None);
    }
}
