//! Why draws and dispatches were not run on the host, counted per frame for
//! a line of the frame report in every build (the diagnostics builds'
//! `pipeline::note_drop` names each pipeline). Port of the drop reasons of
//! coolfox 77bc5d19; its table counts (06a90d33) are not carried here.

use std::sync::atomic::{AtomicU64, Ordering};

/// Why a draw with a host pipeline could not be prepared on the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unprepared {
    /// No host pipeline.
    NoPipeline,
    /// A draw or mesh dispatch with another kind of pipeline.
    Kind,
    /// Its binding failed (a root view or a table could not be given).
    Other,
}

impl Unprepared {
    /// Every reason, in the order of the frame line.
    const ALL: [Unprepared; 3] = [Unprepared::Kind, Unprepared::NoPipeline, Unprepared::Other];

    /// Its words in the log.
    fn label(self) -> &'static str {
        match self {
            Unprepared::NoPipeline => "no host pipeline",
            Unprepared::Kind => "another kind of pipeline",
            Unprepared::Other => "its binding failed",
        }
    }

    fn index(self) -> usize {
        Unprepared::ALL.iter().position(|&u| u == self).unwrap_or(Unprepared::ALL.len() - 1)
    }
}

/// Why a draw or dispatch was not run on the host: first where its
/// pipeline's host pipeline stands, then, if it has one, what else stopped
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dropped {
    /// No pipeline was set: the title drew without one (it may have gone
    /// without a pipeline a creation method could not make).
    Unset,
    /// Made and never run (`VICTORY_PRECOMPILED_MUTE`).
    Muted,
    /// Its pipeline is left out on purpose.
    LeftOut,
    /// Its host pipeline was still being made past the frame's wait.
    Making,
    /// Its host pipeline could not be made (it does not translate, or the
    /// host refused it).
    Failed,
    /// A stage of the ray-tracing structure builder while it is off.
    BuilderOff,
    /// Rectangles that could not be expanded or drawn.
    Rects,
    /// An indirect execution whose arguments or count lie outside title
    /// buffers, cannot be bounded, or have no host signature.
    Arguments,
    /// A mesh dispatch kept out (`VICTORY_MESH_TEST`).
    MeshOut,
    /// It has a host pipeline; its preparation failed for this reason.
    Prepare(Unprepared),
}

/// [`Dropped`]'s reasons before those of [`Dropped::Prepare`].
const FIXED: [Dropped; 9] = [
    Dropped::Unset,
    Dropped::Muted,
    Dropped::LeftOut,
    Dropped::Making,
    Dropped::Failed,
    Dropped::BuilderOff,
    Dropped::Rects,
    Dropped::Arguments,
    Dropped::MeshOut,
];

/// Places in [`DROPS`]: the fixed reasons, then one per [`Unprepared`].
pub(crate) const DROP_REASONS: usize = FIXED.len() + Unprepared::ALL.len();

impl Dropped {
    fn index(self) -> usize {
        match self {
            Dropped::Prepare(u) => FIXED.len() + u.index(),
            fixed => FIXED.iter().position(|&f| f == fixed).unwrap_or(0),
        }
    }

    fn at(index: usize) -> Dropped {
        FIXED.get(index).copied().unwrap_or_else(|| {
            Dropped::Prepare(Unprepared::ALL.get(index - FIXED.len()).copied().unwrap_or(Unprepared::Other))
        })
    }

    /// Its words in the log.
    fn label(self) -> std::borrow::Cow<'static, str> {
        std::borrow::Cow::Borrowed(match self {
            Dropped::Unset => "no pipeline set",
            Dropped::Muted => "made and never run (VICTORY_PRECOMPILED_MUTE)",
            Dropped::LeftOut => "pipeline left out on purpose",
            Dropped::Making => "host pipeline still being made",
            Dropped::Failed => "host pipeline creation failed",
            Dropped::BuilderOff => "structure builder off",
            Dropped::Rects => "rectangles not drawn",
            Dropped::Arguments => "indirect arguments not usable",
            Dropped::MeshOut => "mesh dispatches kept out (VICTORY_MESH_TEST)",
            Dropped::Prepare(u) => return std::borrow::Cow::Owned(format!("not prepared: {}", u.label())),
        })
    }
}

/// Draws and dispatches dropped since the last [`take_drops`], by
/// [`Dropped::index`]: direct ones (0) and indirect executions (1).
static DROPS: [[AtomicU64; DROP_REASONS]; 2] = [const { [const { AtomicU64::new(0) }; DROP_REASONS] }; 2];

/// Counts a draw or dispatch (`indirect`: an indirect execution) dropped
/// for `why`.
pub(crate) fn count_drop(indirect: bool, why: Dropped) {
    DROPS[usize::from(indirect)][why.index()].fetch_add(1, Ordering::Relaxed);
}

/// [`DROPS`] since the last call: direct, then indirect.
pub(crate) fn take_drops() -> [[u64; DROP_REASONS]; 2] {
    std::array::from_fn(|k| std::array::from_fn(|i| DROPS[k][i].swap(0, Ordering::Relaxed)))
}

/// The frame line's part about the drops of one kind: each reason with
/// any, per frame, most first.
pub(crate) fn drops_line(dropped: &[u64; DROP_REASONS], frames: f64) -> String {
    let frames = frames.max(1.0);
    let mut parts: Vec<(u64, usize)> = dropped.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, &n)| (n, i)).collect();
    parts.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    if parts.is_empty() {
        return "none".to_owned();
    }
    let parts: Vec<String> =
        parts.iter().map(|&(n, i)| format!("{:.1} {}", n as f64 / frames, Dropped::at(i).label())).collect();
    parts.join(", ")
}

/// The frame report's line: why the draws and dispatches it counts as
/// dropped were (in every build; a pipeline whose host pipeline failed is
/// also told once, by its shaders, with "a pipeline without a host
/// pipeline").
pub(crate) fn line(frames: f64) {
    let [direct, indirect] = take_drops();
    tracing::info!(
        "draws and dispatches not run on the host, per frame, by reason: direct: {}; indirect: {}",
        drops_line(&direct, frames),
        drops_line(&indirect, frames)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drop_reason_has_its_own_place_and_words() {
        let mut labels = std::collections::HashSet::new();
        for i in 0..DROP_REASONS {
            let why = Dropped::at(i);
            assert_eq!(why.index(), i, "{why:?}");
            assert!(labels.insert(why.label().into_owned()), "{why:?}");
        }
        assert_eq!(Dropped::Prepare(Unprepared::Kind).index(), FIXED.len());
    }

    #[test]
    fn the_drops_line_names_reasons_with_drops_most_first() {
        let mut dropped = [0u64; DROP_REASONS];
        assert_eq!(drops_line(&dropped, 2.0), "none");
        dropped[Dropped::Failed.index()] = 4;
        dropped[Dropped::Unset.index()] = 800;
        dropped[Dropped::Prepare(Unprepared::Other).index()] = 30;
        assert_eq!(
            drops_line(&dropped, 2.0),
            "400.0 no pipeline set, 15.0 not prepared: its binding failed, 2.0 host pipeline creation failed"
        );
    }

    #[test]
    fn drops_are_counted_by_kind_and_taken_once() {
        count_drop(true, Dropped::MeshOut);
        count_drop(true, Dropped::MeshOut);
        let first = take_drops();
        assert!(first[1][Dropped::MeshOut.index()] >= 2);
        assert_eq!(take_drops()[1][Dropped::MeshOut.index()], 0);
    }
}
