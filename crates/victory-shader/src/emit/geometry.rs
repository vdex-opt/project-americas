//! A geometry program's rings and messages ([`crate::gs`]) as a host
//! geometry shader's inputs, outputs and emits.

use std::collections::{BTreeMap, HashMap};

use super::super::bitcode::{Attr, Cast, V};
use super::{Lower, Parts, Why};
use crate::gfx10::{Fields, Operand};
use crate::gs::{Geometry, Message};
use crate::ir::{Inst, Reg};
use crate::resource::Site;
use crate::structure::Bool;

pub(super) struct GsLower {
    /// Input vertex and byte offset per ring read.
    reads: HashMap<Site, (u8, u32)>,
    /// Byte offset in the lane's area per ring write.
    writes: HashMap<Site, u32>,
    messages: HashMap<Site, Message>,
    /// The bytes of one vertex in a lane's area of the ring (16 per row
    /// of the output signature), or why the ring is not that.
    vertex_bytes: Result<u32, Why>,
    max_vertices: u32,
    /// What the program wrote of the vertex it emits next, by byte in it.
    pending: BTreeMap<u32, V>,
    emitted: u32,
}

impl GsLower {
    pub(super) fn new(g: &Geometry, x: &Parts) -> GsLower {
        let rows = x.outputs.iter().filter_map(|e| e.row).map(|r| r + 1).max().unwrap_or(0);
        let vertex_bytes = if g.writes.is_empty() {
            Ok(0)
        } else if rows == 0 || x.max_vertices == 0 || g.lane_bytes != x.max_vertices * 16 * rows {
            Err("a geometry output ring of another layout than the output signature's")
        } else {
            Ok(16 * rows)
        };
        GsLower {
            reads: g.reads.iter().map(|&(s, v, o)| (s, (v, o))).collect(),
            writes: g.writes.iter().copied().collect(),
            messages: g.messages.iter().copied().collect(),
            vertex_bytes,
            max_vertices: x.max_vertices,
            pending: BTreeMap::new(),
            emitted: 0,
        }
    }
}

impl Lower<'_> {
    /// Ring access `inst` at `(b, i)` of a geometry program: an input
    /// vertex's channels, or the next emitted vertex's. `None` outside
    /// geometry programs.
    pub(super) fn gs_ds(&mut self, inst: &Inst, b: usize, i: usize) -> Option<Result<(), Why>> {
        let gs = self.gs.as_ref()?;
        let read = gs.reads.get(&(b, i)).copied();
        let write = gs.writes.get(&(b, i)).copied();
        Some(self.gs_ring(inst, b, i, read, write))
    }

    fn gs_ring(
        &mut self,
        inst: &Inst,
        b: usize,
        i: usize,
        read: Option<(u8, u32)>,
        write: Option<u32>,
    ) -> Result<(), Why> {
        let Fields::Ds {
            dst,
            data,
            offset0,
            offset1,
            ..
        } = &inst.fields
        else {
            unreachable!()
        };
        let elements = crate::gs::elements(inst.name(), *offset0, *offset1).ok_or("an LDS operation of a geometry program")?;
        if let Some((vertex, base)) = read {
            let Some(Operand::Vector { reg, .. }) = *dst else {
                return Err("an LDS read result");
            };
            let guard = self.guard(b, i)?;
            let mut n = 0;
            for (off, w) in elements {
                for k in 0..w {
                    let byte = base.wrapping_add(off + 4 * k);
                    let (row, ch) = (byte / 16, (byte % 16 / 4) as u8);
                    let (id, col) = u8::try_from(row)
                        .ok()
                        .and_then(|row| self.find_input(row, ch))
                        .ok_or("a geometry input the signature does not have")?;
                    let x = self.gs_input(id, col, vertex)?;
                    self.write(inst, Reg::V(reg + n), x, guard);
                    n += 1;
                }
            }
            return Ok(());
        }
        let base = write.ok_or("an LDS access of a geometry program I/O raising did not see")?;
        if self.guard(b, i)?.is_some() || self.x.st.reach[b] != Bool::TRUE {
            return Err("a geometry output written by some invocations only");
        }
        let vertex_bytes = self.gs.as_ref().expect("geometry").vertex_bytes?;
        let mut stores = Vec::new();
        for (e, (off, w)) in elements.into_iter().enumerate() {
            let vals = self.vgprs(inst, data.get(e).ok_or("an LDS write")?, w as u8)?;
            for (k, x) in vals.into_iter().enumerate() {
                stores.push((base.wrapping_add(off + 4 * k as u32), x));
            }
        }
        let gs = self.gs.as_mut().expect("geometry");
        for (byte, x) in stores {
            if byte / vertex_bytes != gs.emitted {
                return Err("a geometry output written for another vertex than the next one");
            }
            gs.pending.insert(byte % vertex_bytes, x);
        }
        Ok(())
    }

    /// Column `col` of input element `id` at vertex `vertex`, as an i32.
    fn gs_input(&mut self, id: usize, col: u8, vertex: u8) -> Result<V, Why> {
        let e = &mut self.s.inputs[id];
        if e.half || e.comp == 1 {
            return Err("a geometry input of 16 bits or booleans");
        }
        e.usage |= 1 << col;
        let float = e.comp == 9;
        let (name, ty) = if float {
            ("loadInput.f32", self.s.t.f32)
        } else {
            ("loadInput.i32", self.s.t.i32)
        };
        let args = [
            self.s.m.i32(id as u32),
            self.s.m.i32(0),
            self.s.m.i8(col),
            self.s.m.i32(u32::from(vertex)),
        ];
        let entry = self.s.entry;
        let v = self.s.op(entry, name, Attr::ReadNone, ty, 4, &args);
        Ok(if float {
            self.s.m.cast(entry, Cast::Bitcast, v, self.s.t.i32)
        } else {
            v
        })
    }

    /// `s_sendmsg` at `(b, i)` of a geometry program: GS_EMIT stores what
    /// the program wrote of the vertex and emits it, GS_CUT ends the strip.
    pub(super) fn gs_message(&mut self, b: usize, i: usize) -> Result<(), Why> {
        let message = self
            .gs
            .as_ref()
            .and_then(|g| g.messages.get(&(b, i)).copied())
            .ok_or("a message of a geometry program I/O raising did not see")?;
        let Message::Gs { emit, cut, stream } = message else {
            return Ok(());
        };
        if stream != 0 {
            return Err("a geometry program emitting to a stream after the first");
        }
        if self.x.st.reach[b] != Bool::TRUE {
            return Err("a geometry emit some invocations skip");
        }
        if emit {
            let gs = self.gs.as_mut().expect("geometry");
            gs.emitted += 1;
            if gs.emitted > gs.max_vertices {
                return Err("a geometry program emitting more vertices than it declares");
            }
            let pending = std::mem::take(&mut gs.pending);
            for (byte, x) in pending {
                let (row, ch) = (byte / 16, (byte % 16 / 4) as u8);
                let id = self
                    .s
                    .outputs
                    .iter()
                    .position(|o| o.row == Some(row) && ch >= o.col && ch < o.col + o.cols)
                    .ok_or("a geometry output the signature does not have")?;
                let el = &mut self.s.outputs[id];
                if el.half {
                    return Err("a 16-bit geometry output");
                }
                let col = ch - el.col;
                el.usage |= 1 << col;
                let (suffix, x) = if el.comp == 9 {
                    (".f32", self.as_float(x))
                } else {
                    (".i32", x)
                };
                let args = [self.s.m.i32(id as u32), self.s.m.i32(0), self.s.m.i8(col), x];
                let void = self.s.t.void;
                self.s
                    .op(self.cur, &format!("storeOutput{suffix}"), Attr::NoUnwind, void, 5, &args);
            }
            let (void, stream) = (self.s.t.void, self.s.m.i8(0));
            self.s.op(self.cur, "emitStream", Attr::NoUnwind, void, 97, &[stream]);
        }
        if cut {
            let (void, stream) = (self.s.t.void, self.s.m.i8(0));
            self.s.op(self.cur, "cutStream", Attr::NoUnwind, void, 98, &[stream]);
        }
        Ok(())
    }
}
