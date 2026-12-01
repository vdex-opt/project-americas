//! Geometry programs ([`crate::gs`]): a program made as the console's
//! compiler makes the second half of a merged stage (the prologue that
//! enables the wave's primitives, input vertices read from the vertex
//! half's LDS items at the offsets in v0 and v1, its vertices written to
//! the lane's area of the output ring and emitted) as a host geometry
//! shader. Hand-assembled for GFX10 (wave64).

use super::container::{self, SigElement};
use super::{HostShader, emit};
use crate::dxbc::{Container, FourCC};
use crate::native::{HwStage, NativeProgram, StageIo};
use crate::{ShaderError, io, resource, structure};

fn element(name: &str, index: u32, kind: u8, row: u32) -> SigElement {
    SigElement {
        name: name.into(),
        index,
        kind,
        comp: 9,
        interp: 0,
        row: Some(row),
        col: 0,
        cols: 4,
        usage: 15,
        half: false,
    }
}

/// Two rows on both sides: a position and a float4.
fn rows() -> Vec<SigElement> {
    vec![element("SV_Position", 0, 3, 0), element("TEXCOORD", 0, 0, 1)]
}

/// The prologue and ring addresses: EXEC from the wave's primitive count
/// (merged wave info, s3 bits 8-15), the ring base from the driver's table
/// at user data 0-1 (s8, s9) and s2, 96 bytes a lane (three vertices of
/// two rows) at v9.
const PROLOGUE: [u32; 17] = [
    0x9400_FF03, 0x0008_0008, // s_bfe_i32 s0, s3, 0x80008
    0x92FE_8000, // s_bfm_b64 exec, s0, 0
    0xBE80_0308, // s_mov_b32 s0, s8
    0x8701_FF09, 0x0000_00FF, // s_and_b32 s1, s9, 0xff
    0xF400_0000, 0xFA00_00B8, // s_load_dword s0, s[0:1], 0xb8
    0xD765_0002, 0x0001_00C1, // v_mbcnt_lo_u32_b32 v2, -1, 0
    0xD766_0002, 0x0002_04C1, // v_mbcnt_hi_u32_b32 v2, -1, v2
    0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
    0x8F00_8800, // s_lshl_b32 s0, s0, 8
    0x8100_0200, // s_add_i32 s0, s0, s2
    0xD543_0009, 0x0002_04FF, // v_mad_u32_u24 v9, 96, v2, s0
];

/// Vertex `n`'s LDS offset (in dwords), times 4, into v4.
fn vertex_address(n: u8) -> Vec<u32> {
    match n {
        // (v0 << 2) & 0x3fffc
        0 => vec![0x3406_0082, 0x3608_06FF, 0x0003_FFFC],
        // (v0 >> 16) << 2
        1 => vec![0x2C06_0090, 0x3408_0682],
        // (v1 & 0xffff) << 2
        _ => vec![0x3606_02FF, 0x0000_FFFF, 0x3408_0682],
    }
}

/// Reads both rows of input vertex `n` into v[10:17] and writes them as
/// emitted vertex `slot` (32 bytes a vertex), then emits it.
fn copy_vertex(n: u8, slot: u32) -> Vec<u32> {
    let mut w = vertex_address(n);
    w.extend([
        0xDBFC_0000, 0x0A00_0004, // ds_read_b128 v[10:13], v4
        0xDBFC_0010, 0x0E00_0004, // ds_read_b128 v[14:17], v4 offset:16
        0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
        0xDB7C_0000 | 32 * slot, 0x0000_0A09, // ds_write_b128 v9, v[10:13] offset:32 slot
        0xDB7C_0010 | 32 * slot, 0x0000_0E09, // ds_write_b128 v9, v[14:17] offset:32 slot + 16
        0xBF90_0022, // s_sendmsg sendmsg(MSG_GS, GS_OP_EMIT, 0)
    ]);
    w
}

const END: [u32; 5] = [
    0xBF90_0012, // s_sendmsg sendmsg(MSG_GS, GS_OP_CUT, 0)
    0xBF8C_0000, // s_waitcnt 0
    0xBF90_0003, // s_sendmsg sendmsg(MSG_GS_DONE, GS_OP_NOP)
    0xBF81_0000, // s_endpgm
    0xBF81_0000, // (padding)
];

/// The prologue, the three input vertices copied to the vertices emitted
/// (in `order`), the strip's end. The literal of the lane's 96 bytes
/// follows `v_mad_u32_u24`.
fn program(order: [u8; 3]) -> Vec<u32> {
    let mut w = PROLOGUE.to_vec();
    w.push(96);
    for (slot, n) in order.into_iter().enumerate() {
        w.extend(copy_vertex(n, slot as u32));
    }
    w.extend(END);
    w
}

/// PSV0: runtime info 1 of a geometry shader (triangles in, strips out,
/// stream 0, a position; `max` vertices), no signature records.
fn psv0(max: u16) -> Vec<u8> {
    let mut info = Vec::new();
    for x in [3u32, 5, 1, 1, 0, u32::MAX] {
        info.extend(x.to_le_bytes());
    }
    info.extend([2, 0]);
    info.extend(max.to_le_bytes());
    info.extend([0; 24]);
    let mut d = (info.len() as u32).to_le_bytes().to_vec();
    d.extend(info);
    d.extend([0; 12]);
    d
}

fn translate_with(words: &[u32], max: u16, layout: Vec<crate::RootParam>) -> Result<HostShader, ShaderError> {
    let native = NativeProgram {
        stage: HwStage::Gs,
        wave64: true,
        vgprs: 24,
        layout,
        used: vec![],
        io: StageIo::None,
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    };
    let (isg1, osg1) = (container::signature(&rows(), true), container::signature(&rows(), false));
    let psv = psv0(max);
    let bytes = crate::dxbc::build(&[(FourCC::ISG1, &isg1), (FourCC::OSG1, &osg1), (FourCC::PSV0, &psv)]);
    let c = Container::parse(&bytes)?;
    let p = crate::spill::build(&native)?;
    let st = structure::structure(&p)?;
    let res = resource::track(&p, &native.layout, native.stage, Some(&st))?;
    let io = io::raise(&p, &native)?;
    emit(&c, &native, &p, &st, &io, &res)
}

fn translate(words: &[u32]) -> Result<HostShader, ShaderError> {
    translate_with(words, 3, vec![])
}

fn refusal(r: Result<HostShader, ShaderError>) -> &'static str {
    match r {
        Err(ShaderError::Unsupported { what, .. }) => what,
        Err(e) => panic!("{e}"),
        Ok(_) => panic!("translated"),
    }
}

/// The program is a geometry shader of three vertices, triangles in and
/// strips out; the validator, where there is one, accepts it.
#[test]
fn a_geometry_program_becomes_a_geometry_shader() {
    let gs = translate(&program([0, 1, 2])).unwrap();
    assert_eq!(gs.stage, HwStage::Gs);
    let c = Container::parse(&gs.dxil).unwrap();
    // Program version: geometry (2), shader model 6.6.
    assert_eq!(c.part(FourCC::DXIL).unwrap().data[..4], [0x66, 0, 2, 0]);
    let psv = c.part(FourCC::PSV0).unwrap().data;
    assert_eq!(psv[4..17], [3, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0, 1]);
    // Geometry stage, three vertices, two inputs, two outputs.
    assert_eq!(psv[28..34], [2, 0, 3, 0, 2, 2]);
    #[cfg(windows)]
    if let Ok(mut v) = super::validator::Validator::load(super::validator::Validator::default_path().as_deref()) {
        v.validate(&mut gs.dxil.clone()).unwrap();
    }
}

/// The prologue's EXEC write becomes "every lane", the same size; code
/// that does not start so is left alone.
#[test]
fn the_prologue_enables_every_lane() {
    let bytes = |w: &[u32]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let mut code = bytes(&program([0, 1, 2]));
    let before = code.clone();
    crate::gs::live_lanes(&mut code);
    assert_eq!(code[8..12], 0xBEFE_04C1u32.to_le_bytes());
    assert_eq!((&code[..8], &code[12..]), (&before[..8], &before[12..]));
    // The count from another field of s3 (bits 0-7: the vertex half's).
    let mut other = before.clone();
    other[4..8].copy_from_slice(&0x0008_0000u32.to_le_bytes());
    let kept = other.clone();
    crate::gs::live_lanes(&mut other);
    assert_eq!(other, kept);
}

/// The driver's table is no root parameter: refused where one is in user
/// data 0 and 1, and outside geometry programs (as before).
#[test]
fn the_drivers_table_is_a_geometry_programs_own() {
    use crate::native::{RootParam, RootType};
    let table = RootParam {
        root: RootType::Table,
        table_offset_dwords: 0,
        sgprs: 1,
        base_register: 0,
        user_data: 0,
        slot: 0,
    };
    assert!(translate_with(&program([0, 1, 2]), 3, vec![table]).is_err());
    let code: Vec<u8> = PROLOGUE[3..8]
        .iter()
        .chain(&[0xBF81_0000])
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let p = crate::ir::build(&code, true, 24).unwrap();
    let r = resource::track(&p, &[], HwStage::Gs, None).unwrap();
    assert_eq!(r.scalar.len(), 1);
    assert_eq!((r.scalar[0].1.param, r.scalar[0].1.offset), (resource::STAGE_TABLE, 0xB8));
    assert!(resource::track(&p, &[], HwStage::Ps, None).is_err());
}

/// Refused: a vertex written after the one it should be (here the
/// second, before the first is emitted), more vertices than declared, a
/// ring address without the lane's area.
#[test]
fn rings_it_cannot_follow_are_refused() {
    let mut early = program([0, 1, 2]);
    // The first vertex's rows written as the second's.
    let first = PROLOGUE.len() + 1 + vertex_address(0).len();
    early[first + 5] += 32;
    early[first + 7] += 32;
    assert_eq!(refusal(translate(&early)), "a geometry output written for another vertex than the next one");
    assert_eq!(
        refusal(translate_with(&program([0, 1, 2]), 2, vec![])),
        "a geometry output ring of another layout than the output signature's"
    );
    let mut no_lane = program([0, 1, 2]);
    // v_mad_u32_u24 v9, 96, 0, s0: no lane.
    no_lane[16] = 0x80 << 9 | 0xFF;
    assert_eq!(
        refusal(translate(&no_lane)),
        "a geometry program's write to no output vertex"
    );
}

/// On the host (WARP), the shader between a pass-through vertex and pixel
/// shader draws the triangle as without it; with the vertices emitted in
/// another order (the same triangle) too, so each output carries its own
/// vertex's rows; with one vertex three times, nothing.
#[test]
#[cfg(windows)]
#[ignore = "opens a D3D12 (WARP) device"]
fn the_geometry_shader_draws_the_triangle_it_reads() {
    use super::host::{Draw, Host};
    let Ok(host) = Host::new(true) else {
        eprintln!("no SM 6.6 WARP device; skipped");
        return;
    };
    let (vs, ps) = super::rect::tests::pass_through();
    let root = host.root_signature(&vs, &ps).unwrap();
    // Position (z 0.5, w 1) and an interpolant that is the position.
    let vertex = |(x, y): (f32, f32)| [x, y, 0.5, 1.0, x, y, 0.0, 1.0];
    let vertices = [(-1.0, 1.0), (1.0, 1.0), (-1.0, -1.0)].map(vertex).concat();
    let draw = |gs: Option<&[u8]>| {
        let pso = host.pipeline_with_gs(&root, &vs.dxil, gs, &ps.dxil).unwrap();
        let d = Draw {
            roots: Vec::new(),
            textures: &[],
            samplers: &[],
            vertices: &vertices,
            stride: 32,
            size: (8, 8),
            mesh_groups: 0,
        };
        host.draw(&root, &pso, &d).unwrap()
    };
    let plain = draw(None);
    assert!(plain.iter().filter(|t| t[3] != 0.0).count() >= 24);
    for order in [[0, 1, 2], [1, 2, 0]] {
        let gs = translate(&program(order)).unwrap();
        assert_eq!(draw(Some(&gs.dxil)), plain, "order {order:?}");
    }
    // (the stage is in the draw: one vertex three times covers nothing)
    let point = translate(&program([0, 0, 0])).unwrap();
    assert!(draw(Some(&point.dxil)).iter().all(|t| t[3] == 0.0));
}
