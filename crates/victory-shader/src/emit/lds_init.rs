//! LDS accumulators' constant first values, stored at a compute program's entry behind a group
//! barrier (`Lower::hoist_lds_inits`). Port of trustno1-coder/VIctory-NVIDIA PR #35 (wike1701,
//! itself a port of fxceless/victory-fork 918163, GPL-3.0) as the coolfox tree had it (its
//! ae086254). A child module of `lower.rs`, so it shares the emitter's state, in a file of its
//! own: `lower.rs` is at the repository's file size limit.
//!
//! Tile compute programs seed LDS accumulators from one thread after per-pixel early-outs, then
//! take `ds_min` / `ds_max` / `ds_add` / ... over them. Where that thread has left, the others
//! start from whatever LDS held (on NVIDIA: anything), and the tile comes out wrong (dark
//! tiles). `emit::seed` covers the one 0 / -1 seed at LDS 0 by moving the title's own six
//! words; this covers every dword that is written with one constant only and accumulated into
//! with that constant as the operation's identity.

use super::{Lower, StageIo};
use crate::gfx10::{Fields, Operand};
use crate::ir::{EXEC, Inst, Program, Reg, Value};

#[cfg(test)]
thread_local! {
    /// A test's choice for [`lds_init_hoist_on`], for its thread only.
    static TEST_ON: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Whether accumulator initialisations are also stored at the start of the program
/// ([`lds_init_hoists`]); `VICTORY_LDS_INIT_HOIST=0` turns it off. Part of the translation: the
/// shader cache keys on it (as on every switch this crate's source names).
pub(in crate::emit) fn lds_init_hoist_on() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ON.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_LDS_INIT_HOIST").is_none_or(|v| v != "0"))
}

/// The value an LDS dword must start with for the atomic `name` to accumulate into it (`min`
/// of everything with `u32::MAX`, `max` with `0`, ...): `None` for an operation that is not
/// such an accumulation.
fn accumulator_identity(name: &str) -> Option<u32> {
    Some(match name.replace("_rtn", "").as_str() {
        "ds_min_u32" | "ds_and_b32" => u32::MAX,
        "ds_max_u32" | "ds_add_u32" | "ds_or_b32" | "ds_xor_b32" => 0,
        "ds_min_i32" => 0x7FFF_FFFF,
        "ds_max_i32" => 0x8000_0000,
        _ => return None,
    })
}

/// The LDS dwords (below `dwords`, the program's own) that the program initialises for
/// accumulation, with their starting value: a dword every write to which is a `ds_write_b32`
/// or `ds_write2_b32` of one constant at a constant address, and every atomic on which
/// accumulates with that constant as identity (at least one). Nothing for a program with any
/// other LDS write or atomic, or one at an address that is not a constant.
///
/// Ported from `fxceless/victory-fork` commit `a918163` (GPL-3.0): tile compute programs have
/// thread 0 store starting min/max after per-pixel early returns before every thread runs
/// `ds_min_u32`/`ds_max_u32`. When thread 0 returns early, atomics combine with uninitialised
/// LDS. Storing those constants at program entry behind a group barrier ensures every lane sees
/// the identity value.
pub(in crate::emit) fn lds_init_hoists(p: &Program, dwords: u32) -> Vec<(u32, u32)> {
    let constant = |insts: &[Inst], i: usize, x: Value| -> Option<u32> {
        let d = insts[..i]
            .iter()
            .rposition(|j| j.writes.iter().any(|w| w.1 == x))?;
        let Fields::Valu(f) = &insts[d].fields else {
            return None;
        };
        let plain = insts[d].name() == "v_mov_b32"
            && f.abs == 0
            && f.neg == 0
            && !f.clamp
            && f.omod == 0
            && f.opsel == 0
            && f.sdwa.is_none()
            && f.dpp.is_none()
            && insts[d + 1..i]
                .iter()
                .all(|j| j.write(Reg::S(EXEC)).is_none() && j.write(Reg::S(EXEC + 1)).is_none());
        if !plain {
            return None;
        }
        match f.src.first()? {
            Operand::Const(c) => crate::resource::inline(*c),
            Operand::Literal(k) => Some(*k),
            _ => None,
        }
    };
    let operand = |insts: &[Inst], i: usize, o: Option<&Operand>| -> Option<u32> {
        let &Operand::Vector { reg, .. } = o? else {
            return None;
        };
        constant(insts, i, insts[i].read(Reg::V(reg))?)
    };
    let mut stores: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    let mut atomics: std::collections::BTreeMap<u32, Vec<u32>> = std::collections::BTreeMap::new();
    for block in &p.blocks {
        let insts = &block.insts;
        for (i, inst) in insts.iter().enumerate() {
            let Fields::Ds {
                addr,
                data,
                offset0,
                offset1,
                gds,
                ..
            } = &inst.fields
            else {
                continue;
            };
            let name = inst.name();
            if *gds
                || name.starts_with("ds_swizzle")
                || name.contains("permute")
                || name.starts_with("ds_read")
            {
                continue;
            }
            let Some(base) = operand(insts, i, addr.as_ref()) else {
                return Vec::new();
            };
            let single = u32::from(*offset0) | u32::from(*offset1) << 8;
            let dword = |bytes: u32| base.wrapping_add(bytes) / 4;
            match name {
                "ds_write_b32" | "ds_write2_b32" => {
                    let at: &[u32] = if name == "ds_write_b32" {
                        &[single]
                    } else {
                        &[u32::from(*offset0) * 4, u32::from(*offset1) * 4]
                    };
                    for (n, &bytes) in at.iter().enumerate() {
                        let Some(k) = operand(insts, i, data.get(n)) else {
                            return Vec::new();
                        };
                        stores.entry(dword(bytes)).or_default().push(k);
                    }
                }
                _ => {
                    let Some(identity) = accumulator_identity(name) else {
                        return Vec::new();
                    };
                    atomics.entry(dword(single)).or_default().push(identity);
                }
            }
        }
    }
    stores
        .into_iter()
        .filter_map(|(dword, values)| {
            let k = values[0];
            let ids = atomics.get(&dword)?;
            (dword < dwords && values.iter().all(|&v| v == k) && ids.iter().all(|&v| v == k))
                .then_some((dword, k))
        })
        .collect()
}

impl Lower<'_> {
    /// The LDS dwords a compute program initialises for accumulation ([`lds_init_hoists`]),
    /// stored with their starting values by every thread first thing, then a group barrier:
    /// every thread of the group is still here, before any other LDS access.
    pub(super) fn hoist_lds_inits(&mut self) {
        let StageIo::Cs(cs) = self.x.native.io else {
            return;
        };
        // (not where the program's LDS is not kept: a lifted ray query's dead accesses)
        if self.s.mesh.is_some() || self.s.lds_dwords == 0 || !lds_init_hoist_on() {
            return;
        }
        let own = (cs.lds_bytes() / 4).min(self.s.lds_dwords);
        let inits = lds_init_hoists(self.x.p, own);
        if inits.is_empty() {
            return;
        }
        let e = self.s.entry;
        let lds = self.s.lds();
        for (dword, value) in inits {
            let (at, k) = (self.s.m.i32(dword), self.s.m.i32(value));
            let ptr = self.s.m.element(e, lds, at);
            self.s.m.store(e, ptr, k);
        }
        self.group_sync(e);
        #[cfg(test)]
        {
            self.barriers += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Parts, TEST_HOST_WAVE, TEST_RDNA, lower};
    use super::*;
    use crate::native::{ComputeIo, HwStage, NativeProgram};
    use crate::{io, ir, resource, structure};

    /// The tile compute programs' LDS pattern: thread 0 alone stores the tile's starting maximum
    /// (0, dword 0) and minimum (-1, dword 1), then every thread `ds_max_u32`s and `ds_min_u32`s
    /// its key in and reads both back. `max_start` replaces the 0; `stray` adds a write at an
    /// address that is no constant; `atomics: false` leaves the atomics out.
    fn tile_min_max(max_start: u32, stray: bool, atomics: bool) -> NativeProgram {
        let mut body = vec![
            0xBE8C_047E, // s_mov_b64 s[12:13], exec
            0x7D92_0080, // v_cmpx_eq_u32 exec, 0, v0
            0x7E06_02FF,
            max_start,   // v_mov_b32 v3, max_start
            0x7E08_02C1, // v_mov_b32 v4, -1
            0x7E0A_0280, // v_mov_b32 v5, 0
            0xD838_0100,
            0x0004_0305, // ds_write2_b32 v5, v3, v4 offset1:1
            0xBEFE_040C, // s_mov_b64 exec, s[12:13]
            0x7E0A_0280, // v_mov_b32 v5, 0
        ];
        if stray {
            body.extend([0xD834_0000, 0x0000_0000]); // ds_write_b32 v0, v0
        }
        if atomics {
            body.extend([
                0xD81C_0004,
                0x0000_0005, // ds_min_u32 v5, v0 offset:4
                0xD820_0000,
                0x0000_0005, // ds_max_u32 v5, v0
            ]);
        }
        body.extend([0xD8DC_0100, 0x0600_0005]); // ds_read2_b32 v[6:7], v5 offset1:1
        body.push(0xBF81_0000); // s_endpgm
        NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 16,
            layout: vec![],
            used: vec![],
            // 512 bytes of LDS, the thread id in v0
            io: StageIo::Cs(ComputeIo { rsrc2: 1 << 15, threads: [64, 1, 1] }),
            code: body.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    #[test]
    fn accumulator_first_values_are_found() {
        let hoists = |program: NativeProgram| {
            let p = ir::build(&program.code, program.wave64, program.vgprs).unwrap();
            lds_init_hoists(&p, 128)
        };
        assert_eq!(hoists(tile_min_max(0, false, true)), [(0, 0), (1, u32::MAX)]);
        // A start value that is not the maximum's identity stays where it is.
        assert_eq!(hoists(tile_min_max(5, false, true)), [(1, u32::MAX)]);
        // Plain stores without atomics are not accumulators.
        assert_eq!(hoists(tile_min_max(0, false, false)), []);
        // Any write at an address that is no constant: nothing.
        assert_eq!(hoists(tile_min_max(0, true, true)), []);
        // Only the program's own dwords.
        let p = tile_min_max(0, false, true);
        let p = ir::build(&p.code, p.wave64, p.vgprs).unwrap();
        assert_eq!(lds_init_hoists(&p, 1), [(0, 0)]);
    }

    #[test]
    fn identities_are_those_of_the_accumulations() {
        assert_eq!(accumulator_identity("ds_min_u32"), Some(u32::MAX));
        assert_eq!(accumulator_identity("ds_min_rtn_u32"), Some(u32::MAX));
        assert_eq!(accumulator_identity("ds_max_u32"), Some(0));
        assert_eq!(accumulator_identity("ds_add_rtn_u32"), Some(0));
        assert_eq!(accumulator_identity("ds_min_i32"), Some(i32::MAX as u32));
        assert_eq!(accumulator_identity("ds_max_i32"), Some(i32::MIN as u32));
        assert_eq!(accumulator_identity("ds_sub_u32"), None);
        assert_eq!(accumulator_identity("ds_cmpst_b32"), None);
        assert_eq!(accumulator_identity("ds_write_b64"), None);
    }

    /// The program lowers with the first values stored at the entry behind one more group
    /// barrier than without the switch, and the validator (where there is one) accepts both.
    #[test]
    fn the_first_values_are_stored_at_the_entry_behind_a_barrier() {
        let program = tile_min_max(0, false, true);
        let p = ir::build(&program.code, program.wave64, program.vgprs).unwrap();
        let st = structure::structure(&p).unwrap();
        let res = resource::track(&p, &program.layout, program.stage, Some(&st)).unwrap();
        let io = io::raise(&p, &program).unwrap();
        let parts = Parts {
            native: &program,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: vec![],
            outputs: vec![],
            prims: vec![],
            mesh_stride: 0,
            max_vertices: 0,
        };
        // (a host of 64-lane waves like the console's: the program as it is)
        let prev_wave = TEST_HOST_WAVE.replace(Some(64));
        let prev_rdna = TEST_RDNA.replace(Some(1));
        TEST_ON.set(Some(false));
        let off = lower(&parts);
        TEST_ON.set(Some(true));
        let on = lower(&parts);
        TEST_ON.set(None);
        TEST_RDNA.set(prev_rdna);
        TEST_HOST_WAVE.set(prev_wave);
        let (off, on) = (off.unwrap(), on.unwrap());
        assert_eq!(on.barriers, off.barriers + 1);
        assert!(on.dxil.len() > off.dxil.len());
        #[cfg(windows)]
        {
            use crate::emit::validator::Validator;
            if let Ok(mut v) = Validator::load(Validator::default_path().as_deref()) {
                for mut dxil in [off.dxil, on.dxil] {
                    v.validate(&mut dxil).unwrap();
                }
            }
        }
    }
}
