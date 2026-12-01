//! The title's shader archive (`shaders.rpf` beside its executable): its
//! SGD5 records, indexed by the digest in the `HASH` part of the container
//! each one holds. The pipelines the title makes from its precompiled form
//! (device method 0x218, see `device`) name each stage's program only by
//! that digest, as the last entry of the stage's metadata; the container
//! with it is the one the translator takes, as for any other pipeline.
//!
//! The index is built once, on a thread of its own, from the moment the
//! device is made (a second or two over the 400 MB archive: only the first
//! bytes of each container are inflated); the first lookup waits for it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Bytes of each container inflated to find its `HASH` part: the parts
/// before the program are a few hundred bytes. Containers whose `HASH`
/// part lies further are inflated whole.
const PREFIX: usize = 4096;

/// A digest of a container's `HASH` part.
pub(crate) type Digest = [u8; 16];

/// Records by the digest of their container: the offset of the marker and
/// the record's name (`<group>:CS_<name>_<hash>_Wrapped` and the like).
#[derive(Debug, Default)]
pub(crate) struct Index {
    path: PathBuf,
    records: HashMap<Digest, (usize, Option<Box<str>>)>,
}

static PATH: OnceLock<PathBuf> = OnceLock::new();
static INDEX: OnceLock<Option<Index>> = OnceLock::new();

/// The title's shader archive is `path`; its index is built from now on.
/// `VICTORY_PRECOMPILED=0`: nothing is read (no pipeline is made by digest).
pub fn use_shader_archive(path: PathBuf) {
    if std::env::var_os("VICTORY_PRECOMPILED").is_some_and(|v| v == "0") {
        return;
    }
    if PATH.set(path).is_ok() {
        let spawned = std::thread::Builder::new()
            .name("shader archive index".to_owned())
            .spawn(|| {
                index();
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "no thread for the shader archive index; it is built at its first use");
        }
    }
}

fn index() -> Option<&'static Index> {
    INDEX
        .get_or_init(|| {
            let path = PATH.get()?;
            let began = std::time::Instant::now();
            match Index::build(path) {
                Ok(index) => {
                    tracing::info!(
                        path = %path.display(),
                        containers = index.records.len(),
                        ms = began.elapsed().as_millis() as u64,
                        "shader archive indexed by container digest"
                    );
                    Some(index)
                }
                Err(e) => {
                    tracing::warn!(path = %path.display(), error = %e, "the shader archive cannot be read; pipelines named by digest are not made");
                    None
                }
            }
        })
        .as_ref()
}

/// The container whose `HASH` part holds `digest`, from the title's
/// archive; `None` without an archive or such a container.
pub(crate) fn container(digest: &Digest) -> Option<Vec<u8>> {
    index()?.container(digest)
}

/// The name of the record whose container has `digest`, if it has one.
pub(crate) fn name(digest: &Digest) -> Option<&'static str> {
    index()?.records.get(digest)?.1.as_deref()
}

impl Index {
    /// Reads every record of the archive at `path`; the first of several
    /// records with one digest is kept.
    pub(crate) fn build(path: &Path) -> std::io::Result<Self> {
        let data = std::fs::read(path)?;
        let mut records = HashMap::new();
        for r in victory_game::sgd5::records(&data) {
            let digest = r
                .unpack_prefix(PREFIX)
                .and_then(|c| digest(&c))
                .or_else(|| r.unpack().and_then(|c| digest(&c)));
            if let Some(d) = digest {
                records.entry(d).or_insert((r.offset, r.name.map(Box::from)));
            }
        }
        Ok(Self {
            path: path.to_owned(),
            records,
        })
    }

    /// The container with `digest`, read from the archive again.
    pub(crate) fn container(&self, digest: &Digest) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let at = self.records.get(digest)?.0;
        // The record: its size word 4 bytes before the marker, and the 6
        // bytes before the marker that the record reader looks at.
        let start = at.checked_sub(8)?;
        let mut file = std::fs::File::open(&self.path).ok()?;
        let mut head = [0u8; 8];
        file.seek(SeekFrom::Start(start as u64)).ok()?;
        file.read_exact(&mut head).ok()?;
        let n = u32::from_le_bytes(head[4..8].try_into().expect("4 bytes")) as usize;
        let mut bytes = vec![0u8; 8 + n];
        file.seek(SeekFrom::Start(start as u64)).ok()?;
        file.read_exact(&mut bytes).ok()?;
        victory_game::sgd5::record_at(&bytes, 8)?.unpack()
    }
}

/// The digest of a container's `HASH` part (flags, then 16 bytes), from
/// as many of its first bytes as `c` holds; `None` if the part is not
/// among them.
pub(crate) fn digest(c: &[u8]) -> Option<Digest> {
    let u32_at = |o: usize| -> Option<usize> {
        Some(u32::from_le_bytes(c.get(o..o + 4)?.try_into().ok()?) as usize)
    };
    if c.get(0..4)? != b"DXBC" {
        return None;
    }
    let parts = u32_at(0x1c)?.min(64);
    (0..parts).find_map(|i| {
        let at = u32_at(0x20 + 4 * i)?;
        (c.get(at..at + 4)? == b"HASH").then(|| c.get(at + 12..at + 28)?.try_into().ok())?
    })
}

/// The digest a stage's metadata names its program by, in the pipelines
/// the title makes from its precompiled form: the metadata is 32-byte
/// entries after a header (16 bytes for graphics stages, 24 for compute),
/// and the last entry is kind 0x43 with the 16 bytes after its kind word.
pub(crate) fn stage_digest(meta: &[u8]) -> Option<Digest> {
    let last = meta.len().checked_sub(0x20)?;
    let entry = &meta[last..];
    (u32::from_le_bytes(entry[..4].try_into().ok()?) == 0x43).then(|| entry[4..20].try_into().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A container with `parts` (four-character code, data), laid out as
    /// DXBC lays them out (the container digest and sizes are not checked
    /// here).
    fn container_with(parts: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let table = 0x20 + 4 * parts.len();
        let mut out = b"DXBC".to_vec();
        out.extend([0u8; 16]);
        out.extend(1u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend((parts.len() as u32).to_le_bytes());
        let mut at = table;
        let mut body = Vec::new();
        for (code, data) in parts {
            out.extend((at as u32).to_le_bytes());
            body.extend(code.iter());
            body.extend((data.len() as u32).to_le_bytes());
            body.extend(data);
            at += 8 + data.len();
        }
        out.extend(body);
        let size = out.len() as u32;
        out[0x18..0x1c].copy_from_slice(&size.to_le_bytes());
        out
    }

    fn hash_part(digest: Digest) -> Vec<u8> {
        let mut data = 0u32.to_le_bytes().to_vec();
        data.extend(digest);
        data
    }

    /// An SGD5 record as the archive stores one (see `victory_game::sgd5`).
    fn record_bytes(name: &str, payload: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; zlib_rs::compress_bound(payload.len())];
        let config = zlib_rs::DeflateConfig {
            window_bits: -15,
            ..zlib_rs::DeflateConfig::new(6)
        };
        let (packed, rc) = zlib_rs::compress_slice(&mut buf, payload, config);
        assert_eq!(rc, zlib_rs::ReturnCode::Ok);
        let n = (packed.len() + 12) as u32;
        let mut out = vec![0xF4, 0x01, 0, 0, name.len() as u8 + 1];
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&[0, 0x3c]);
        for v in [n, 0x000D_DCE7, n, payload.len() as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(packed);
        out
    }

    #[test]
    fn reads_the_hash_part_from_the_first_bytes() {
        let d: Digest = core::array::from_fn(|i| i as u8 + 1);
        let c = container_with(&[
            (b"SFI0", vec![0; 8]),
            (b"HASH", hash_part(d)),
            (b"DXIL", vec![0xAB; 9000]),
        ]);
        assert_eq!(digest(&c), Some(d));
        assert_eq!(digest(&c[..200]), Some(d), "the parts before the program suffice");
        assert_eq!(digest(&c[..40]), None, "cut before the part");
        let without = container_with(&[(b"SFI0", vec![0; 8]), (b"DXIL", vec![1; 64])]);
        assert_eq!(digest(&without), None);
        assert_eq!(digest(b"DXBX and more bytes than a header needs, padded......"), None);
    }

    #[test]
    fn reads_the_digest_a_stage_names() {
        let d: Digest = core::array::from_fn(|i| 0xF0 ^ i as u8);
        // A compute stage's metadata: a 24-byte header, one resource entry,
        // then the digest entry.
        let mut meta = vec![3, 4, 0, 0, 4, 1, 0, 0, 0x60, 0, 0, 0];
        meta.resize(24, 0);
        meta.extend(0x41u32.to_le_bytes());
        meta.resize(24 + 0x20, 0);
        meta.extend(0x43u32.to_le_bytes());
        meta.extend(d);
        meta.resize(24 + 0x40, 0);
        assert_eq!(stage_digest(&meta), Some(d));
        // The last entry is not the digest entry, or there is none.
        assert_eq!(stage_digest(&meta[..24 + 0x20]), None);
        assert_eq!(stage_digest(&meta[..0x10]), None);
    }

    #[test]
    fn finds_a_container_in_an_archive_by_its_digest() {
        let digests: Vec<Digest> = (0..3u8).map(|k| core::array::from_fn(|i| k * 16 + i as u8)).collect();
        let containers: Vec<Vec<u8>> = digests
            .iter()
            .enumerate()
            .map(|(k, &d)| {
                // The second one keeps its HASH part past the prefix.
                let pad = if k == 1 { PREFIX + 100 } else { 4 };
                container_with(&[
                    (b"SFI0", vec![k as u8; pad]),
                    (b"HASH", hash_part(d)),
                    (b"DXIL", vec![k as u8; 3000]),
                ])
            })
            .collect();
        let mut archive = b"RPF9 and the archive's own bytes".to_vec();
        archive.extend(b"SGD5");
        for (k, c) in containers.iter().enumerate() {
            archive.extend(vec![0u8; 0x1000 - archive.len() % 0x1000]);
            archive.extend(record_bytes(&format!("CS_test{k}_Wrapped"), c));
        }
        // Not a container: no digest, not indexed.
        archive.extend(record_bytes("PS_plain_Wrapped", b"no container here"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shaders.rpf");
        std::fs::write(&path, &archive).unwrap();

        let index = Index::build(&path).unwrap();
        assert_eq!(index.records.len(), 3);
        for (k, (d, c)) in digests.iter().zip(&containers).enumerate() {
            assert_eq!(index.container(d).as_ref(), Some(c));
            assert_eq!(index.records[d].1.as_deref(), Some(format!("CS_test{k}_Wrapped").as_str()));
        }
        assert_eq!(index.container(&[0xEE; 16]), None);
    }
}
