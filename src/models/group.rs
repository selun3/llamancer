//! Conservative shard grouping. Completeness means all expected shard numbers are present, not loadability.
use super::Candidate;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub files: Vec<Candidate>,
    pub expected: u64,
    pub complete: bool,
    pub projector: bool,
}
/// Known publisher naming convention for separate MTP draft weights.
/// Do not infer standalone compatibility from a quantization name.
pub fn mtp_draft(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().starts_with("mtp-"))
}
impl Group {
    pub fn draft(&self) -> bool {
        self.files.first().is_some_and(|f| mtp_draft(&f.path))
    }
    pub fn runnable(&self) -> bool {
        self.complete && !self.projector && !self.draft()
    }
    pub fn bytes(&self) -> u64 {
        self.files
            .iter()
            .fold(0u64, |sum, f| sum.saturating_add(f.bytes))
    }
    pub fn elements(&self) -> u64 {
        self.files
            .iter()
            .fold(0u64, |sum, f| sum.saturating_add(f.metadata.elements))
    }
}
/// Logical bytes of indexed GGUF files, not allocated disk blocks or reclaimable space.
/// Duplicate indexed paths count once. Conflicting metadata is explicitly counted
/// as unclassified rather than attributed to multiple categories.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct IndexedStorage {
    pub files: usize,
    pub runnable_bytes: u64,
    pub auxiliary_bytes: u64,
    pub incomplete_bytes: u64,
    pub unclassified_bytes: u64,
}

impl IndexedStorage {
    pub fn total(&self) -> u64 {
        self.runnable_bytes
            .saturating_add(self.auxiliary_bytes)
            .saturating_add(self.incomplete_bytes)
            .saturating_add(self.unclassified_bytes)
    }
}

pub fn indexed_storage(groups: &[Group]) -> IndexedStorage {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Class {
        Runnable,
        Auxiliary,
        Incomplete,
        Conflicting,
    }
    let mut files = BTreeMap::<&Path, (u64, Class)>::new();
    for group in groups {
        let class = if !group.complete {
            Class::Incomplete
        } else if group.projector || group.draft() {
            Class::Auxiliary
        } else {
            Class::Runnable
        };
        for file in &group.files {
            files
                .entry(file.path.as_path())
                .and_modify(|(bytes, previous)| {
                    if *bytes != file.bytes || *previous != class {
                        *previous = Class::Conflicting;
                    }
                    *bytes = (*bytes).max(file.bytes);
                })
                .or_insert((file.bytes, class));
        }
    }
    let mut result = IndexedStorage {
        files: files.len(),
        ..Default::default()
    };
    for (bytes, class) in files.into_values() {
        let total = match class {
            Class::Runnable => &mut result.runnable_bytes,
            Class::Auxiliary => &mut result.auxiliary_bytes,
            Class::Incomplete => &mut result.incomplete_bytes,
            Class::Conflicting => &mut result.unclassified_bytes,
        };
        *total = total.saturating_add(bytes);
    }
    result
}

/// Return same-directory complete projector candidates, never auto-attach a guess.
pub fn projector_candidates<'a>(model: &Group, groups: &'a [Group]) -> Vec<&'a Group> {
    let parent = model.files.first().and_then(|f| f.path.parent());
    groups
        .iter()
        .filter(|g| {
            g.projector && g.complete && g.files.len() == 1 && g.files[0].path.parent() == parent
        })
        .collect()
}
pub(crate) fn shard(path: &Path) -> Option<(&str, u64, u64)> {
    let stem = path.file_stem()?.to_str()?;
    let (left, total) = stem.rsplit_once("-of-")?;
    let (base, index) = left.rsplit_once('-')?;
    if index.len() != 5
        || total.len() != 5
        || !index
            .bytes()
            .chain(total.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let index = index.parse().ok()?;
    let total = total.parse().ok()?;
    if index == 0 || total < 2 || index > total {
        return None;
    }
    Some((base, index, total))
}
pub fn group(files: Vec<Candidate>) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut shards: BTreeMap<(PathBuf, String, u64), Vec<(u64, Candidate)>> = BTreeMap::new();
    for f in files {
        if let Some((base, index, total)) = shard(&f.path) {
            let key = (
                f.path.parent().unwrap_or(Path::new("")).to_path_buf(),
                base.to_owned(),
                total,
            );
            shards.entry(key).or_default().push((index, f));
        } else {
            let name = f
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let expected = f.metadata.split_count.unwrap_or(1);
            let complete = expected == 1 && f.metadata.split_no.unwrap_or(0) == 0;
            let projector = name.to_ascii_lowercase().starts_with("mmproj")
                || f.metadata.architecture.as_deref() == Some("clip");
            groups.push(Group {
                name,
                files: vec![f],
                expected,
                complete,
                projector,
            });
        }
    }
    for ((_, name, expected), mut entries) in shards {
        entries.sort_by_key(|(i, _)| *i);
        let indices: BTreeSet<_> = entries.iter().map(|(i, _)| *i).collect();
        let consistent = entries.iter().all(|(i, f)| {
            f.metadata.split_count == Some(expected) && f.metadata.split_no == Some(i - 1)
        });
        let complete =
            consistent && indices.len() as u64 == expected && entries.len() == indices.len();
        let projector = name.to_ascii_lowercase().starts_with("mmproj")
            || entries
                .first()
                .is_some_and(|(_, f)| f.metadata.architecture.as_deref() == Some("clip"));
        groups.push(Group {
            name,
            files: entries.into_iter().map(|(_, f)| f).collect(),
            expected,
            complete,
            projector,
        });
    }
    groups.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    groups
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::gguf::Metadata;
    fn f(i: u64) -> Candidate {
        Candidate {
            path: format!("/models/test-{i:05}-of-00002.gguf").into(),
            bytes: 100,
            version: 3,
            metadata: Metadata {
                split_no: Some(i - 1),
                split_count: Some(2),
                ..Default::default()
            },
        }
    }
    #[test]
    fn projector_candidates_are_local_and_unambiguous_by_user_choice() {
        let model = group(vec![f(1), f(2)]).remove(0);
        let candidate = |path: &str| Candidate {
            path: path.into(),
            bytes: 100,
            version: 3,
            metadata: Metadata {
                architecture: Some("clip".into()),
                ..Default::default()
            },
        };
        let groups = group(vec![
            candidate("/models/projector.gguf"),
            candidate("/other/mmproj.gguf"),
        ]);
        let matches = projector_candidates(&model, &groups);
        assert_eq!(matches.len(), 1);
        assert_eq!(
            matches[0].files[0].path,
            Path::new("/models/projector.gguf")
        );
    }
    #[test]
    fn indexed_storage_counts_unique_paths_and_conflicts_once() {
        let complete = group(vec![f(1), f(2)]).remove(0);
        let duplicate = complete.clone();
        let incomplete = group(vec![f(1)]).remove(0);
        let aux = group(vec![Candidate {
            path: "/models/mmproj.gguf".into(),
            bytes: 50,
            version: 3,
            metadata: Default::default(),
        }])
        .remove(0);
        let summary = indexed_storage(&[complete.clone(), duplicate, aux.clone()]);
        assert_eq!(summary.files, 3);
        assert_eq!(summary.runnable_bytes, 200);
        assert_eq!(summary.auxiliary_bytes, 50);
        assert_eq!(summary.total(), 250);
        let conflict = indexed_storage(&[complete, incomplete.clone(), aux]);
        assert_eq!(conflict.files, 3);
        assert_eq!(conflict.unclassified_bytes, 100);
        assert_eq!(conflict.runnable_bytes, 100);
        assert_eq!(conflict.total(), 250);
        assert_eq!(indexed_storage(&[incomplete]).incomplete_bytes, 100);
        assert_eq!(indexed_storage(&[]).total(), 0);
    }

    #[test]
    fn complete_and_missing() {
        let all = group(vec![f(2), f(1)]);
        assert_eq!(all.len(), 1);
        assert!(all[0].complete);
        assert_eq!(all[0].bytes(), 200);
        assert!(!group(vec![f(2)])[0].complete);
    }
    #[test]
    fn mismatch() {
        let mut bad = f(2);
        bad.metadata.split_no = Some(0);
        assert!(!group(vec![f(1), bad])[0].complete);
    }
}
