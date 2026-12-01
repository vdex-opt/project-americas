//! Big working vectors kept across frames (`VICTORY_KEEP_SCRATCH`; off by
//! default: made and freed each time, as before). Port of coolfox b6df3aba
//! and 8239af28.
//!
//! The Windows heap gives every block of about 512 KiB and more its own
//! `VirtualAlloc` and hands it back with `VirtualFree` when it is freed, so
//! a vector that big made and freed every frame faults all its pages in
//! again every frame: 140-150 MB and some 36,000 page faults a second in a
//! ray tracing run of coolfox, most of them on the submitting thread and the
//! thread that lands, in the frames that ran long. The biggest were the
//! retired objects buried after a landing (20,000 descriptor slots'
//! resources a frame), the texture read-backs' tiled bytes, the steps of a
//! submission and the ranges of copies in the card's memory. (A build with
//! the `mimalloc` feature keeps freed blocks itself for a while; what this
//! saves there is not measured.)
//!
//! A [`Kept`] takes its thread's vector of that kind (always empty, with
//! the capacity it grew to) and gives it back, cleared, when it goes; one
//! bigger than [`MOST`] bytes is let go instead. A thread whose vector is
//! taken already (a nested use) gets a new one, as before. Nothing of an
//! earlier use can be read through one: it comes with no elements, and
//! grows only by what its user puts in.
//!
//! Off by default. In coolfox three runs out of three with all sites on
//! drew textures speckled (2026-11-30) and none of five without; the screens
//! per site were not conclusive, as the tree had a random texture fault of
//! its own then. The sites can be turned on one by one to find out.

use std::cell::Cell;
use std::sync::OnceLock;
use std::thread::LocalKey;

/// Vectors of more bytes than this are not kept.
const MOST: usize = 64 << 20;

/// Every site: `bury` (the retired objects dropped after a landing), `runs`
/// (the card's hash runs in `Host::card_before`), `joined`
/// (`shadow::joined` and `joined_piece_runs` work in place), `does` (card
/// steps' steps).
const ALL: [&str; 4] = ["bury", "runs", "joined", "does"];

/// The places whose vectors are kept, from `VICTORY_KEEP_SCRATCH`'s value:
/// `1` all of [`ALL`], or a list of them with commas between; unset, empty
/// or `0`: none. (Coolfox's two other sites are not sites here: the texture
/// read-backs' tiled bytes are kept by `texback::with_tiled_scratch` with or
/// without the switch, and the runs merged under flights' writes are not
/// gathered in a vector in this tree.)
fn parse(value: Option<&str>) -> Option<Vec<String>> {
    let v = value?.trim();
    if v.is_empty() || v == "0" {
        return None;
    }
    Some(if v == "1" {
        ALL.iter().map(|s| s.to_string()).collect()
    } else {
        v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    })
}

fn sites() -> &'static Option<Vec<String>> {
    static SITES: OnceLock<Option<Vec<String>>> = OnceLock::new();
    SITES.get_or_init(|| {
        let list = parse(std::env::var("VICTORY_KEEP_SCRATCH").ok().as_deref())?;
        let unknown: Vec<&String> = list.iter().filter(|s| !ALL.contains(&s.as_str())).collect();
        if !unknown.is_empty() {
            tracing::warn!(?unknown, known = ?ALL, "VICTORY_KEEP_SCRATCH names places that are not kept here");
        }
        tracing::info!(sites = ?list, "big working vectors are kept across frames, not made and freed each time (VICTORY_KEEP_SCRATCH)");
        Some(list)
    })
}

/// Whether the vectors of `site` are kept ([`sites`]).
pub(crate) fn on(site: &str) -> bool {
    sites().as_ref().is_some_and(|list| list.iter().any(|s| s == site))
}

/// A thread's kept vector of one kind, taken: given back cleared when it
/// goes.
pub(crate) struct Kept<T: 'static> {
    v: Vec<T>,
    home: Option<&'static LocalKey<Cell<Vec<T>>>>,
}

impl<T: 'static> Kept<T> {
    /// The vector kept in `home` for `site` (empty), or a new one when that
    /// site's are not kept.
    pub(crate) fn take(site: &str, home: &'static LocalKey<Cell<Vec<T>>>) -> Self {
        Self::take_if(on(site), home)
    }

    fn take_if(kept: bool, home: &'static LocalKey<Cell<Vec<T>>>) -> Self {
        if kept {
            // (During the thread's end the key may be gone: then a new one.)
            let mut v = home.try_with(Cell::take).unwrap_or_default();
            // (It was given back cleared; once more, so that nothing of an
            // earlier use is ever in it whatever put it there.)
            v.clear();
            Kept { v, home: Some(home) }
        } else {
            Kept { v: Vec::new(), home: None }
        }
    }
}

impl<T: 'static> std::ops::Deref for Kept<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.v
    }
}

impl<T: 'static> std::ops::DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.v
    }
}

impl<T: 'static> Drop for Kept<T> {
    fn drop(&mut self) {
        let mut v = std::mem::take(&mut self.v);
        // The elements go here, outside any lock of the caller's.
        v.clear();
        if let Some(home) = self.home
            && v.capacity().saturating_mul(size_of::<T>().max(1)) <= MOST
        {
            // (During the thread's end the key may be gone: then it is just freed.)
            let _ = home.try_with(|cell| cell.set(v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static V: Cell<Vec<u64>> = const { Cell::new(Vec::new()) };
        static DROPS: Cell<Vec<std::rc::Rc<()>>> = const { Cell::new(Vec::new()) };
    }

    #[test]
    fn the_switch_names_all_sites_or_some() {
        assert_eq!(parse(None), None);
        assert_eq!(parse(Some("")), None);
        assert_eq!(parse(Some(" 0 ")), None);
        assert_eq!(parse(Some("1")).unwrap(), ALL);
        assert_eq!(parse(Some("bury, does,")).unwrap(), ["bury", "does"]);
    }

    /// A kept vector comes back empty with its capacity, shorter uses see
    /// nothing of longer ones before them, and its elements are dropped when
    /// it goes, not when it is next taken.
    #[test]
    fn a_kept_vector_comes_back_empty_with_its_capacity() {
        let mut k = Kept::take_if(true, &V);
        k.extend(0..1000);
        let at = k.as_ptr();
        drop(k);
        let mut k = Kept::take_if(true, &V);
        assert!(k.is_empty());
        assert!(k.capacity() >= 1000);
        assert_eq!(k.as_ptr(), at);
        // A shorter use, grown by `resize`: zeros, not the old numbers.
        k.resize(10, 0);
        assert_eq!(&k[..], &[0u64; 10]);
        // A nested use gets another vector, and the outer one is kept.
        let mut inner = Kept::take_if(true, &V);
        inner.push(7);
        assert_ne!(inner.as_ptr(), at);
        drop(inner);
        drop(k);
        let k = Kept::take_if(true, &V);
        assert!(k.is_empty());
        assert_eq!(k.as_ptr(), at);
        drop(k);

        let one = std::rc::Rc::new(());
        let mut k = Kept::take_if(true, &DROPS);
        k.push(one.clone());
        assert_eq!(std::rc::Rc::strong_count(&one), 2);
        drop(k);
        assert_eq!(std::rc::Rc::strong_count(&one), 1);
    }

    #[test]
    fn without_the_switch_nothing_is_kept() {
        thread_local! {
            static OFF: Cell<Vec<u64>> = const { Cell::new(Vec::new()) };
        }
        let mut k = Kept::take_if(false, &OFF);
        k.extend(0..100);
        drop(k);
        assert_eq!(OFF.with(Cell::take).capacity(), 0);
    }

    #[test]
    fn a_vector_past_the_most_is_let_go() {
        thread_local! {
            static BIG: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
        }
        let mut k = Kept::take_if(true, &BIG);
        k.reserve(MOST + 1);
        drop(k);
        assert_eq!(Kept::take_if(true, &BIG).capacity(), 0);
    }
}
