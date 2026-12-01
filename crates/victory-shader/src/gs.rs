//! Geometry programs (decision 0003): the console's geometry stage as a
//! host geometry shader.
//!
//! The console runs a geometry program as the second half of a merged
//! hardware stage, after the vertex program compiled as its first half
//! (the `Es` program of the vertex shader's container). That half writes
//! each vertex's outputs to LDS, row `r` of the vertex container's output
//! signature at bytes `16 r` of the vertex's item; the geometry half finds
//! the three vertices of its triangle at the dword offsets the hardware
//! gives it in v0 (vertex 0 in bits 0-15, vertex 1 in bits 16-31) and v1
//! (vertex 2 in bits 0-15). It writes the vertices it emits to LDS too,
//! each lane to its own area of a ring the console's driver places (its
//! base comes from a table the driver gives in user data 0 and 1,
//! [`crate::resource::STAGE_TABLE`], and the merged stage's system SGPRs):
//! vertex `n` at bytes `n * 16 * rows`, row `r` of the geometry container's
//! output signature at `16 r` in it. `s_sendmsg` GS_EMIT then passes the
//! vertex on (the driver's code after the program exports it), GS_CUT ends
//! the strip.
//!
//! On the host, a geometry shader invocation is one primitive: the input
//! rows are `loadInput` of the vertex, the vertex's ring writes are its
//! `storeOutput`, made at its emit (D3D's outputs are undefined after an
//! emit, the console's area only holds what was written), and the emit and
//! cut are `emitStream` and `cutStream`. That holds for programs whose LDS
//! accesses are all such ring accesses at addresses this module can follow
//! ([`raise`]); others are refused. The host primitive is always a live
//! one: the console's lanes past the wave's count of primitives (merged
//! wave info, s3 bits 8-15) do not run, which is what the program's first
//! EXEC write says ([`live_lanes`]).

use crate::ShaderError;
use crate::gfx10::{Fields, NULL, Operand};
use crate::ir::{Inst, Program, Reg, Value};
use crate::native::{HwStage, NativeProgram};
use crate::resource::Site;

/// What a geometry program's LDS accesses and messages mean.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geometry {
    /// LDS reads of an input vertex: its index in the primitive and the
    /// byte offset in its item of the instruction's address (its own
    /// offset fields come on top).
    pub reads: Vec<(Site, u8, u32)>,
    /// LDS writes to the lane's area of the output ring: the byte offset in
    /// that area of the instruction's address (its offset fields come on
    /// top).
    pub writes: Vec<(Site, u32)>,
    /// The bytes of the ring each lane has: the stride of the lane in the
    /// writes' address.
    pub lane_bytes: u32,
    pub messages: Vec<(Site, Message)>,
}

/// A geometry program's `s_sendmsg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    /// GS_OP_EMIT (`cut` false), GS_OP_CUT (`emit` false) or GS_OP_EMIT_CUT,
    /// on a stream.
    Gs { emit: bool, cut: bool, stream: u8 },
    /// MSG_GS_DONE: the wave is done; nothing on the host.
    Done,
    /// GS_OP_NOP.
    Nop,
}

/// `s_sendmsg` message ids and operations (`imm` bits 3-0, 5-4, 9-8).
const MSG_GS: u16 = 2;
const MSG_GS_DONE: u16 = 3;

/// The machine word of `s_mov_b64 exec, -1`.
const EXEC_ALL: u32 = 0xBEFE_04C1;

/// `code` (a geometry program's) with its EXEC prologue made the host's:
/// the console enables the lanes below the wave's count of primitives,
/// `s_bfm_b64 exec, sN, 0` of `sN = s_bfe(s3, 8 bits from bit 8)` (merged
/// wave info); a host invocation is always a primitive, so every lane is
/// live (`s_mov_b64 exec, -1`, the same size). Unchanged if the code does
/// not start that way: each EXEC write is then refused as usual.
pub fn live_lanes(code: &mut [u8]) {
    let Ok(insts) = crate::gfx10::decode(code) else {
        return;
    };
    let mut count = None;
    for i in &insts {
        let fields = i.fields(true);
        // Scalar ALU instructions only before it (and the compiler's `v_nop`
        // hash words, `s_inst_prefetch`).
        let Fields::Sop { dst, src, .. } = &fields else {
            if matches!(i.name(), Some("v_nop" | "s_inst_prefetch")) {
                continue;
            }
            return;
        };
        let dst_code = match dst {
            Some(Operand::Scalar { code, .. }) => Some(*code),
            _ => None,
        };
        match i.name() {
            Some("s_bfe_i32" | "s_bfe_u32")
                if matches!(src[..], [Operand::Scalar { code: 3, .. }, Operand::Literal(0x0008_0008)]) =>
            {
                count = dst_code;
            }
            Some("s_bfm_b64")
                if dst_code == Some(crate::ir::EXEC)
                    && count.is_some()
                    && matches!(src[..], [Operand::Scalar { code, .. }, Operand::Const(128)] if Some(code) == count)
                    && i.words.len() == 1 =>
            {
                let at = i.offset;
                code[at..at + 4].copy_from_slice(&EXEC_ALL.to_le_bytes());
                return;
            }
            _ => {
                // Anything else that writes s3, the count or EXEC first: not the prologue.
                if dst_code.is_some_and(|c| c == 3 || Some(c) == count || c == crate::ir::EXEC || c == crate::ir::EXEC + 1) {
                    return;
                }
            }
        }
    }
}

/// A 32-bit value as a sum of symbols times constants, plus a constant
/// (modulo 2^32).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Lin {
    terms: Vec<(Sym, u32)>,
    constant: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sym {
    /// The 16-bit vertex offset field `n` of v0 and v1 (in dwords).
    Field(u8),
    /// The lane's index in the console wave.
    Lane,
    /// A uniform value made only of what the console's driver gives the
    /// program (system SGPRs, its table): the output ring's base.
    Ring(Value),
}

impl Lin {
    fn constant(c: u32) -> Lin {
        Lin { terms: Vec::new(), constant: c }
    }

    fn sym(s: Sym) -> Lin {
        Lin { terms: vec![(s, 1)], constant: 0 }
    }

    fn add(mut self, other: Lin) -> Lin {
        self.constant = self.constant.wrapping_add(other.constant);
        for (s, k) in other.terms {
            match self.terms.iter_mut().find(|t| t.0 == s) {
                Some(t) => t.1 = t.1.wrapping_add(k),
                None => self.terms.push((s, k)),
            }
        }
        self.terms.retain(|t| t.1 != 0);
        self.terms.sort();
        self
    }

    fn scale(mut self, k: u32) -> Lin {
        self.constant = self.constant.wrapping_mul(k);
        for t in &mut self.terms {
            t.1 = t.1.wrapping_mul(k);
        }
        self.terms.retain(|t| t.1 != 0);
        self
    }

    /// The bits each term occupies (from, count, and whether bits past 31
    /// fell off), if every term is a field or the lane times a power of two,
    /// the ranges disjoint, and the constant 0: then masks and right shifts
    /// act on each term alone.
    fn bits(&self, wave64: bool) -> Option<Vec<(Sym, u32, u32, bool)>> {
        if self.constant != 0 {
            return None;
        }
        let mut out: Vec<(Sym, u32, u32, bool)> = Vec::new();
        for &(s, k) in &self.terms {
            let width = match s {
                Sym::Field(_) => 16,
                Sym::Lane => 5 + u32::from(wave64),
                Sym::Ring(_) => return None,
            };
            if !k.is_power_of_two() {
                return None;
            }
            let shift = k.trailing_zeros();
            let (width, cut) = if shift + width > 32 { (32 - shift, true) } else { (width, false) };
            if out.iter().any(|&(_, a, w, _)| a < shift + width && shift < a + w) {
                return None;
            }
            out.push((s, shift, width, cut));
        }
        Some(out)
    }

    fn and(self, mask: u32, wave64: bool) -> Option<Lin> {
        let bits = self.bits(wave64)?;
        let mut out = Lin::constant(0);
        for (s, shift, width, cut) in bits {
            let field = if width == 32 { u32::MAX } else { ((1u32 << width) - 1) << shift };
            // (a term with bits cut off is not the symbol times a constant)
            if mask & field == field && !cut {
                out = out.add(Lin { terms: vec![(s, 1 << shift)], constant: 0 });
            } else if mask & field != 0 {
                return None;
            }
        }
        Some(out)
    }

    fn lshr(self, n: u32, wave64: bool) -> Option<Lin> {
        if n == 0 {
            return Some(self);
        }
        let bits = self.bits(wave64)?;
        let mut out = Lin::constant(0);
        for (s, shift, width, cut) in bits {
            if shift >= n && !cut {
                out = out.add(Lin { terms: vec![(s, 1 << (shift - n))], constant: 0 });
            } else if shift + width > n || shift >= n {
                return None;
            }
        }
        Some(out)
    }

    /// A bit field of `width` bits from bit `n`.
    fn field(self, n: u32, width: u32, wave64: bool) -> Option<Lin> {
        let x = self.lshr(n, wave64)?;
        if width >= 32 { Some(x) } else { x.and((1 << width) - 1, wave64) }
    }
}

struct Forms<'a> {
    p: &'a Program,
    native: &'a NativeProgram,
    defs: std::collections::HashMap<Value, &'a Inst>,
    inputs: std::collections::HashMap<Value, Reg>,
}

impl Forms<'_> {
    /// `v` as a [`Lin`], if this module can follow it.
    fn vector(&self, v: Value, depth: u32) -> Option<Lin> {
        if depth > 32 {
            return None;
        }
        if let Some(&reg) = self.inputs.get(&v) {
            return match reg {
                Reg::V(n @ 0..=1) => Some(
                    Lin::sym(Sym::Field(2 * n)).add(Lin::sym(Sym::Field(2 * n + 1)).scale(1 << 16)),
                ),
                _ => None,
            };
        }
        let inst = self.defs.get(&v)?;
        if inst.writes.first().map(|w| w.1) != Some(v) {
            return None;
        }
        let Fields::Valu(f) = &inst.fields else {
            return None;
        };
        if f.dpp.is_some() || f.abs != 0 || f.neg != 0 || f.clamp || f.omod != 0 {
            return None;
        }
        if f.sdwa.is_some_and(|s| s.dst_sel != 6) {
            return None;
        }
        let wave64 = self.p.wave64;
        let src = |k: usize| -> Option<Lin> {
            let op = f.src.get(k)?;
            let x = self.operand(inst, op, depth)?;
            match f.sdwa {
                Some(s) => {
                    if s.sext >> k & 1 != 0 {
                        return None;
                    }
                    match s.src_sel[k.min(1)] {
                        6 => Some(x),
                        sel @ 0..=3 => x.field(8 * u32::from(sel), 8, wave64),
                        sel @ 4..=5 => x.field(16 * u32::from(sel - 4), 16, wave64),
                        _ => None,
                    }
                }
                None => Some(x),
            }
        };
        let konst = |k: usize| -> Option<u32> {
            let x = src(k)?;
            x.terms.is_empty().then_some(x.constant)
        };
        match inst.name() {
            "v_mov_b32" => src(0),
            "v_lshlrev_b32" => Some(src(1)?.scale(1 << (konst(0)? & 31))),
            "v_lshrrev_b32" => src(1)?.lshr(konst(0)? & 31, wave64),
            "v_and_b32" => match (konst(0), konst(1)) {
                (Some(m), _) => src(1)?.and(m, wave64),
                (_, Some(m)) => src(0)?.and(m, wave64),
                _ => None,
            },
            "v_bfe_u32" => src(0)?.field(konst(1)? & 31, konst(2)? & 31, wave64),
            "v_add_nc_u32" | "v_add_u32" | "v_add_co_u32" => Some(src(0)?.add(src(1)?)),
            "v_lshl_add_u32" => Some(src(0)?.scale(1 << (konst(1)? & 31)).add(src(2)?)),
            "v_mad_u32_u24" => {
                // (24-bit operands: lanes, fields times small constants)
                let small = |x: &Lin| x.bits(wave64).is_some_and(|b| b.iter().all(|&(_, s, w, cut)| !cut && s + w <= 24));
                let (a, b) = (src(0)?, src(1)?);
                let product = match (konst(0), konst(1)) {
                    (Some(k), _) if k < 1 << 24 && small(&b) => b.scale(k),
                    (_, Some(k)) if k < 1 << 24 && small(&a) => a.scale(k),
                    _ => return None,
                };
                Some(product.add(src(2)?))
            }
            // The lane, in a wave of 32 (of 64 only with the high half, below).
            "v_mbcnt_lo_u32_b32" if !wave64 && konst(0) == Some(u32::MAX) => {
                Some(Lin::sym(Sym::Lane).add(src(1)?))
            }
            "v_mbcnt_hi_u32_b32" if wave64 && konst(0) == Some(u32::MAX) => {
                let Some(&Operand::Vector { reg, .. }) = f.src.get(1) else {
                    return None;
                };
                let lo = self.defs.get(&inst.read(Reg::V(reg))?)?;
                let Fields::Valu(g) = &lo.fields else {
                    return None;
                };
                let first = |k: usize| g.src.get(k).and_then(|o| self.operand(lo, o, depth));
                let plain = g.dpp.is_none() && g.sdwa.is_none() && g.abs == 0 && g.neg == 0;
                (lo.name() == "v_mbcnt_lo_u32_b32"
                    && plain
                    && first(0) == Some(Lin::constant(u32::MAX))
                    && first(1) == Some(Lin::constant(0)))
                .then(|| Lin::sym(Sym::Lane))
            }
            _ => None,
        }
    }

    fn operand(&self, inst: &Inst, op: &Operand, depth: u32) -> Option<Lin> {
        match *op {
            Operand::Vector { reg, .. } => self.vector(inst.read(Reg::V(reg))?, depth + 1),
            Operand::Scalar { code: NULL, .. } => Some(Lin::constant(0)),
            Operand::Scalar { code, .. } => self.scalar(inst.read(Reg::S(code))?, depth + 1),
            Operand::Const(c) => crate::resource::inline(c).map(Lin::constant),
            Operand::Literal(x) => Some(Lin::constant(x)),
            _ => None,
        }
    }

    /// A scalar as a constant (through moves) or a [`Sym::Ring`].
    fn scalar(&self, v: Value, depth: u32) -> Option<Lin> {
        if let Some(c) = self.scalar_constant(v, 0) {
            return Some(Lin::constant(c));
        }
        let _ = depth;
        self.driver_only(v, 0).then(|| Lin::sym(Sym::Ring(v)))
    }

    fn scalar_constant(&self, v: Value, depth: u32) -> Option<u32> {
        if depth > 16 {
            return None;
        }
        let inst = self.defs.get(&v)?;
        if inst.name() != "s_mov_b32" || inst.writes.first().map(|w| w.1) != Some(v) {
            return None;
        }
        let Fields::Sop { src, .. } = &inst.fields else {
            return None;
        };
        match *src.first()? {
            Operand::Const(c) => crate::resource::inline(c),
            Operand::Literal(x) => Some(x),
            Operand::Scalar { code, .. } if code != NULL => self.scalar_constant(inst.read(Reg::S(code))?, depth + 1),
            _ => None,
        }
    }

    /// Whether the scalar `v` is made by scalar instructions from nothing but
    /// the merged stage's system SGPRs (s0-s7), the driver's table address in
    /// user data 0 and 1 (no root parameter there), what the code loads
    /// through that address, and constants.
    fn driver_only(&self, v: Value, depth: u32) -> bool {
        if depth > 32 {
            return false;
        }
        if let Some(&reg) = self.inputs.get(&v) {
            let Reg::S(code) = reg else { return false };
            let first = HwStage::Gs.user_sgpr(0);
            let root = self.native.layout.iter().any(|p| {
                let from = HwStage::Gs.user_sgpr(p.user_data);
                p.sgprs > 0 && (from..from + p.sgprs as u8).any(|r| r == first || r == first + 1)
            });
            return code < first || code < first + 2 && !root;
        }
        let Some(inst) = self.defs.get(&v) else {
            return false;
        };
        let reads_ok = |inst: &Inst| {
            inst.reads
                .iter()
                .filter(|(r, _)| !matches!(r, Reg::Scc))
                .all(|&(r, x)| matches!(r, Reg::S(_)) && self.driver_only(x, depth + 1))
        };
        match &inst.fields {
            Fields::Sop { .. } => {
                // (SCC an instruction reads is one more scalar of the same kind)
                inst.reads.iter().all(|&(r, x)| match r {
                    Reg::Scc => self.driver_only(x, depth + 1),
                    Reg::S(_) => self.driver_only(x, depth + 1),
                    _ => false,
                })
            }
            Fields::Smem { .. } if inst.name().starts_with("s_load_dword") => reads_ok(inst),
            _ => false,
        }
    }
}

/// The byte offsets a `ds_read*` or `ds_write*` adds to its address, with
/// the dwords at each: `None` for other LDS operations.
pub fn elements(name: &str, offset0: u8, offset1: u8) -> Option<Vec<(u32, u32)>> {
    let rest = name.strip_prefix("ds_read").or(name.strip_prefix("ds_write"))?;
    let width = match rest.rsplit('_').next() {
        Some("b32") => 1,
        Some("b64") => 2,
        Some("b96") => 3,
        Some("b128") => 4,
        _ => return None,
    };
    if let Some(pair) = rest.strip_prefix('2') {
        let scale = 4 * width * if pair.starts_with("st64") { 64 } else { 1 };
        return Some(vec![(u32::from(offset0) * scale, width), (u32::from(offset1) * scale, width)]);
    }
    matches!(rest, "_b32" | "_b64" | "_b96" | "_b128")
        .then(|| vec![(u32::from(offset0) | u32::from(offset1) << 8, width)])
}

/// The rings and messages of the geometry program `p` (see the module).
pub fn raise(p: &Program, native: &NativeProgram) -> Result<Geometry, ShaderError> {
    let unsupported = |offset, what| ShaderError::Unsupported { offset, what };
    let forms = Forms {
        p,
        native,
        defs: p
            .blocks
            .iter()
            .flat_map(|b| &b.insts)
            .flat_map(|i| i.writes.iter().map(move |w| (w.1, i)))
            .collect(),
        inputs: p.inputs.iter().map(|&(r, v)| (v, r)).collect(),
    };
    let mut g = Geometry::default();
    let mut ring: Option<(Value, u32)> = None;
    let mut blocks = Vec::new();
    for (b, block) in p.blocks.iter().enumerate() {
        for (i, inst) in block.insts.iter().enumerate() {
            let at = inst.machine.offset;
            let name = inst.name();
            match &inst.fields {
                Fields::Ds { addr, gds, offset0, offset1, .. } => {
                    let address = match addr {
                        Some(op) if !*gds && elements(name, *offset0, *offset1).is_some() => {
                            forms.operand(inst, op, 0)
                        }
                        _ => None,
                    }
                    .ok_or(unsupported(at, "an LDS access of a geometry program to no ring it has"))?;
                    if name.starts_with("ds_read") {
                        match address.terms[..] {
                            [(Sym::Field(f @ 0..=2), 4)] => g.reads.push(((b, i), f, address.constant)),
                            _ => return Err(unsupported(at, "a geometry program's read of no input vertex")),
                        }
                    } else {
                        let (base, lane) = match address.terms[..] {
                            [(Sym::Lane, lane), (Sym::Ring(base), 1)] => (base, lane),
                            _ => return Err(unsupported(at, "a geometry program's write to no output vertex")),
                        };
                        if ring.is_some_and(|r| r != (base, lane)) {
                            return Err(unsupported(at, "a geometry program's writes to more than one ring"));
                        }
                        ring = Some((base, lane));
                        g.writes.push(((b, i), address.constant));
                        blocks.push(b);
                    }
                }
                Fields::Sopp { imm } if name == "s_sendmsg" => {
                    let message = match imm & 0xF {
                        MSG_GS => match imm >> 4 & 3 {
                            0 => Message::Nop,
                            op => Message::Gs {
                                emit: op & 2 != 0,
                                cut: op & 1 != 0,
                                stream: (imm >> 8 & 3) as u8,
                            },
                        },
                        MSG_GS_DONE => Message::Done,
                        _ => return Err(unsupported(at, "a message of a geometry program")),
                    };
                    if !matches!(message, Message::Done | Message::Nop) {
                        blocks.push(b);
                    }
                    g.messages.push(((b, i), message));
                }
                _ if name.starts_with("s_sendmsg") => {
                    return Err(unsupported(at, "a message of a geometry program"));
                }
                _ => {}
            }
        }
    }
    blocks.dedup();
    if blocks.len() > 1 {
        return Err(unsupported(0, "geometry outputs written or emitted in more than one block"));
    }
    g.lane_bytes = ring.map_or(0, |r| r.1);
    Ok(g)
}
