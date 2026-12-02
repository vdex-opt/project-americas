//! The water's transmission tile lists on 32-lane hosts: one slot per lane.
//!
//! Port of trustno1-coder/VIctory-NVIDIA PR #45 (xss3009, "Fix transmission tile allocation on
//! wave32 hosts"). The program that sorts the water's tiles into two lists (front and back)
//! reserves each list's slots for a whole console wave at once: one atomic add of the wave's
//! count, then each lane its place by its rank in the wave. Run as two host waves of 32 that
//! lost tiles and doubled others (the PR's count: 305 missing and 8 twice of 2,306 tiles), and
//! the tiles left out were drawn as dark rectangles on open water. Here each lane the incoming
//! EXEC masks admit reserves its own slot with an add of 1 on the same counter: the masks,
//! counters, list layout, index reversal and branch targets stay the program's. Only for the
//! one program, by container digest and a fingerprint of its code; any other code is left as
//! it is. (`VICTORY_WATER_TILE_APPEND=0`: not.)
//!
//! In this tree the program is otherwise taken in the "without skips" form with the two host
//! waves exchanging their halves of every mask, count, first lane and rank through LDS (21 group
//! barriers and 17 wave operations in the module): the same form the tree this comes from gave
//! it before the rewrite, where the rectangles were seen. Rewritten, the module has no barrier,
//! no LDS and no wave operation at all.
//!
//! Foxhound (v0.8.3) moved this program's patches into the title profile (roles
//! `tile_list_append` and `tile_list_local_plain`, applied by `profile_roles::patch` before
//! translation). Both stay here: a profile's patches are applied first; this built-in rewrite
//! then only takes code that still has the stock fingerprint (a patched program is left as it
//! is), so a run without a profile keeps the fix.

use std::ops::Range;

use crate::native::{HwStage, NativeProgram};

/// The container's digest.
pub(super) const CONTAINER_ID: [u8; 16] = [
    0xf5, 0xd1, 0x0c, 0xde, 0x74, 0x33, 0x37, 0x82, 0xf3, 0x0f, 0x9b, 0xb5, 0x56, 0xc0, 0x73, 0xd4,
];
/// FNV-1a of the program's code.
const PROGRAM_ID: u64 = 0x377a_8d97_4fb8_631f;
const PROGRAM_BYTES: usize = 2112;

/// Whether the rewrite is on (`VICTORY_WATER_TILE_APPEND=0`: off).
pub(super) fn on() -> bool {
    std::env::var_os("VICTORY_WATER_TILE_APPEND").is_none_or(|v| v != "0")
}

/// `native` rewritten, if it is the program (otherwise `None`, and it is translated as it is).
pub(super) fn rewrite(native: &NativeProgram) -> Option<NativeProgram> {
    if native.stage != HwStage::Cs || !native.wave64 || native.code.len() != PROGRAM_BYTES {
        return None;
    }
    let fingerprint = native.code.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    if fingerprint != PROGRAM_ID {
        return None;
    }
    let mut out = native.clone();
    let code = &mut out.code;
    // The incoming EXEC masks already select the two disjoint classes. Keep those masks and
    // the original counters, but reserve one slot per lane. The original v_mov_b32 source is
    // inline constant 0; its low bit makes it inline constant 1. Keep every address, atomic,
    // and wait from the input program. Its branch targets and index reversal stay in place.
    let mut unit_move: [u8; 4] = code[0x6c4..0x6c8].try_into().unwrap();
    unit_move[0] |= 1;
    let nop: [u8; 4] = code[0x6d8..0x6dc].try_into().unwrap();
    inline_append(code, 0x6a8..0x704, unit_move, nop, &[0x6dc..0x6e4, 0x6f0..0x6f4]);
    inline_append(
        code,
        0x70c..0x774,
        unit_move,
        nop,
        &[0x740..0x748, 0x74c..0x754, 0x75c..0x760, 0x770..0x774],
    );
    Some(out)
}

fn inline_append(code: &mut [u8], body: Range<usize>, unit_move: [u8; 4], nop: [u8; 4], kept: &[Range<usize>]) {
    let mut append = Vec::with_capacity(body.len());
    append.extend_from_slice(&unit_move);
    for range in kept {
        append.extend_from_slice(&code[range.clone()]);
    }
    let written = append.len();
    let body = &mut code[body];
    body[..written].copy_from_slice(&append);
    for slot in body[written..].chunks_exact_mut(4) {
        slot.copy_from_slice(&nop);
    }
}

/// Whether the tiles with local lights go to the plain list (`VICTORY_WATER_LOCAL_PLAIN=0`:
/// to their own list, as built).
///
/// `_Tiled_LocalLights` (`6f225b641c5b0708`), which lights those tiles, does not end on a host
/// of 32-lane waves: its lanes loop until the translation's round limit stops the program,
/// so the tiles keep no light at all (capture-4, RTX 4070 SUPER: 35 of 49, the dark block
/// beside a lit boat) and the one dispatch costs 8.5 ms of the card. In the plain list
/// `_Tiled` lights them as any other water tile, without the local lights' share (their
/// glow in the water's volume). Replayed: the block gone from the frame's scene colour, the
/// frame 55.6 -> 45.9 ms on the card. (foxhound 84c55140.)
pub(super) fn local_plain() -> bool {
    std::env::var("VICTORY_WATER_LOCAL_PLAIN").map_or(true, |v| v.trim() != "0")
}

/// The class test at 0x6a0, `v_cmpx_eq_u32 exec, 0, v10` (the lanes whose tile has no local
/// light take the plain list), becomes `v_cmpx_eq_u32 exec, v10, v10`: every lane does. The
/// local list's append then runs for no lane and its count stays 0. `None` (left as it is)
/// for other code, as [`rewrite`].
pub(super) fn local_to_plain(native: &NativeProgram) -> Option<NativeProgram> {
    const AT: usize = 0x6a0;
    const WAS: u32 = 0x7DA4_1480;
    const NOW: u32 = 0x7DA4_150A;
    if native.stage != HwStage::Cs
        || !native.wave64
        || native.code.len() != PROGRAM_BYTES
        || u32::from_le_bytes(native.code[AT..AT + 4].try_into().unwrap()) != WAS
    {
        return None;
    }
    let mut out = native.clone();
    out.code[AT..AT + 4].copy_from_slice(&NOW.to_le_bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{ComputeIo, StageIo};

    fn program(code: Vec<u8>) -> NativeProgram {
        NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 24,
            layout: Vec::new(),
            used: Vec::new(),
            io: StageIo::Cs(ComputeIo { rsrc2: 0, threads: [8, 8, 1] }),
            code,
        }
    }

    #[test]
    fn code_that_is_not_the_program_is_left_as_it_is() {
        // the right size, other code
        assert!(rewrite(&program(vec![0; PROGRAM_BYTES])).is_none());
        // another size
        assert!(rewrite(&program(vec![0; PROGRAM_BYTES - 4])).is_none());
        // a 32-lane program
        let mut p = program(vec![0; PROGRAM_BYTES]);
        p.wave64 = false;
        assert!(rewrite(&p).is_none());
    }

    #[test]
    fn an_append_is_the_unit_move_the_kept_words_and_nops() {
        // words 0-7; the body is words 1-6, of which words 3 and 5 are kept
        let mut code: Vec<u8> = (0u32..8).flat_map(|w| (0x1000 + w).to_le_bytes()).collect();
        let (unit_move, nop) = (0xAAAA_AAAA_u32.to_le_bytes(), 0xBF80_0000_u32.to_le_bytes());
        inline_append(&mut code, 4..28, unit_move, nop, &[12..16, 20..24]);
        let words: Vec<u32> = code.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
        assert_eq!(
            words,
            [0x1000, 0xAAAA_AAAA, 0x1003, 0x1005, 0xBF80_0000, 0xBF80_0000, 0xBF80_0000, 0x1007]
        );
    }

    #[test]
    fn the_class_test_sends_every_lane_to_the_plain_list() {
        let mut code = vec![0; PROGRAM_BYTES];
        code[0x6a0..0x6a4].copy_from_slice(&0x7DA4_1480_u32.to_le_bytes());
        let out = local_to_plain(&program(code)).expect("the class test is found");
        assert_eq!(&out.code[0x6a0..0x6a4], &0x7DA4_150A_u32.to_le_bytes());
        // other code at the place, or another size: left as it is
        assert!(local_to_plain(&program(vec![0; PROGRAM_BYTES])).is_none());
        assert!(local_to_plain(&program(vec![0; PROGRAM_BYTES - 4])).is_none());
    }
}
