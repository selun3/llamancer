//! Library presentation, stable path identities and filtering.
use super::group::Group;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Activity {
    pub last_ready: Option<u64>,
    pub last_download: Option<u64>,
}

impl Activity {
    pub fn latest(self) -> Option<u64> {
        self.last_ready.max(self.last_download)
    }

    /// Update only the download observation; never change the last ready time.
    pub fn with_download(self, completed_at: Option<u64>) -> Self {
        Self {
            last_download: completed_at,
            ..self
        }
    }
}
pub fn now() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Recent,
    Name,
    SizeAscending,
    SizeDescending,
}
impl Sort {
    pub fn next(self) -> Self {
        match self {
            Self::Recent => Self::Name,
            Self::Name => Self::SizeAscending,
            Self::SizeAscending => Self::SizeDescending,
            Self::SizeDescending => Self::Recent,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => "Recent activity",
            Self::Name => "Name",
            Self::SizeAscending => "Size ↑",
            Self::SizeDescending => "Size ↓",
        }
    }
}
/// GGUF general.file_type follows llama_ftype, not the ggml tensor type enum.
/// Unknown future identifiers remain visible as numeric IDs.
pub fn quantization(id: Option<u64>) -> String {
    match id {
        Some(n) => match n {
            0 => "F32",
            1 => "F16",
            2 => "Q4_0",
            3 => "Q4_1",
            7 => "Q8_0",
            8 => "Q5_0",
            9 => "Q5_1",
            10 => "Q2_K",
            11 => "Q3_K_S",
            12 => "Q3_K_M",
            13 => "Q3_K_L",
            14 => "Q4_K_S",
            15 => "Q4_K_M",
            16 => "Q5_K_S",
            17 => "Q5_K_M",
            18 => "Q6_K",
            19 => "IQ2_XXS",
            20 => "IQ2_XS",
            21 => "Q2_K_S",
            22 => "IQ3_XS",
            23 => "IQ3_XXS",
            24 => "IQ1_S",
            25 => "IQ4_NL",
            26 => "IQ3_S",
            27 => "IQ3_M",
            28 => "IQ2_S",
            29 => "IQ2_M",
            30 => "IQ4_XS",
            31 => "IQ1_M",
            32 => "BF16",
            36 => "TQ1_0",
            37 => "TQ2_0",
            38 => "MXFP4_MOE",
            _ => return format!("Type {n}"),
        }
        .into(),
        None => "Unknown".into(),
    }
}
pub fn identity(group: &Group) -> PathBuf {
    let path = &group.files[0].path;
    if let Some((base, _, total)) = super::group::shard(path) {
        path.with_file_name(format!("{base}-00001-of-{total:05}.gguf"))
    } else {
        path.clone()
    }
}
/// Explicit filename / embedded metadata markers, not a claim about behavior.
/// Absence of a marker never means a model is the original variant.
pub fn variant_markers(group: &Group) -> Vec<&'static str> {
    let m = &group.files[0].metadata;
    let values = std::iter::once(group.name.as_str())
        .chain(m.name.as_deref())
        .chain(m.finetune.as_deref())
        .chain(m.tags.iter().map(String::as_str));
    let tokens: Vec<Vec<String>> = values
        .map(|value| {
            value
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|part| !part.is_empty())
                .map(str::to_ascii_lowercase)
                .collect()
        })
        .collect();
    [
        ("Abliterated", &["abliterated", "abliterate"][..]),
        ("Uncensored", &["uncensored"][..]),
        ("Distilled", &["distill", "distilled"][..]),
        ("Imatrix", &["imatrix"][..]),
    ]
    .into_iter()
    .filter_map(|(label, aliases)| {
        tokens
            .iter()
            .any(|parts| {
                parts.iter().enumerate().any(|(i, part)| {
                    aliases.contains(&part.as_str())
                        && (i == 0 || !matches!(parts[i - 1].as_str(), "not" | "non" | "de" | "no"))
                })
            })
            .then_some(label)
    })
    .collect()
}

pub fn visible(
    groups: &[Group],
    query: &str,
    favorites: &BTreeSet<PathBuf>,
    only_favorites: bool,
    sort: Sort,
    activity: &BTreeMap<PathBuf, Activity>,
) -> Vec<usize> {
    let tokens: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut indices: Vec<_> = groups
        .iter()
        .enumerate()
        .filter_map(|(i, g)| {
            if only_favorites && !favorites.contains(&identity(g)) {
                return None;
            }
            if tokens.is_empty() {
                return Some(i);
            }
            let m = &g.files[0].metadata;
            let haystack = format!(
                "{} {} {} {} {} {} {} {} {} {}",
                g.name,
                m.name.as_deref().unwrap_or(""),
                m.architecture.as_deref().unwrap_or(""),
                quantization(m.file_type),
                g.files[0].path.display(),
                m.author.as_deref().unwrap_or(""),
                m.description.as_deref().unwrap_or(""),
                m.finetune.as_deref().unwrap_or(""),
                m.repo_url.as_deref().unwrap_or(""),
                m.tags.join(" ")
            )
            .to_lowercase();
            tokens.iter().all(|t| haystack.contains(t)).then_some(i)
        })
        .collect();
    indices.sort_by(|&a, &b| {
        let (a, b) = (&groups[a], &groups[b]);
        let order = match sort {
            Sort::Recent => activity
                .get(&identity(b))
                .and_then(|a| a.latest())
                .cmp(&activity.get(&identity(a)).and_then(|a| a.latest()))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            Sort::SizeAscending => a.bytes().cmp(&b.bytes()),
            Sort::SizeDescending => b.bytes().cmp(&a.bytes()),
        };
        order.then_with(|| identity(a).cmp(&identity(b)))
    });
    indices
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{gguf::Metadata, Candidate};
    fn sample(name: &str, bytes: u64, kind: u64) -> Group {
        Group {
            name: name.into(),
            files: vec![Candidate {
                path: format!("/models/{name}.gguf").into(),
                bytes,
                version: 3,
                metadata: Metadata {
                    architecture: Some("qwen".into()),
                    file_type: Some(kind),
                    ..Default::default()
                },
            }],
            expected: 1,
            complete: true,
            projector: false,
        }
    }
    #[test]
    fn explicit_variant_markers_and_metadata_search() {
        let mut group = sample("Qwen-Flash-Next-abliterated", 100, 15);
        let m = &mut group.files[0].metadata;
        m.author = Some("FixturePublisher".into());
        m.description = Some("A coding model".into());
        m.tags = vec!["imatrix".into(), "distilled".into()];
        assert_eq!(
            variant_markers(&group),
            vec!["Abliterated", "Distilled", "Imatrix"]
        );
        assert_eq!(
            visible(
                &[group],
                "fixturepublisher coding",
                &BTreeSet::new(),
                false,
                Sort::Name,
                &BTreeMap::new()
            ),
            vec![0]
        );
        assert!(variant_markers(&sample("plain", 100, 15)).is_empty());
        assert!(variant_markers(&sample("not-abliterated", 100, 15)).is_empty());
        assert!(variant_markers(&sample("deabliterated", 100, 15)).is_empty());
    }

    #[test]
    fn recent_uses_latest_observed_event_then_name_and_never_file_mtime() {
        let groups = vec![
            sample("Z", 10, 15),
            sample("B", 20, 15),
            sample("A", 30, 15),
            sample("C", 40, 15),
        ];
        let mut activity = BTreeMap::new();
        activity.insert(
            identity(&groups[0]),
            Activity {
                last_ready: Some(20),
                last_download: Some(10),
            },
        );
        activity.insert(
            identity(&groups[1]),
            Activity {
                last_ready: None,
                last_download: Some(30),
            },
        );
        assert_eq!(
            visible(
                &groups,
                "",
                &BTreeSet::new(),
                false,
                Sort::default(),
                &activity
            ),
            vec![1, 0, 2, 3]
        );
        assert_eq!(Sort::SizeDescending.next(), Sort::Recent);
    }

    #[test]
    fn download_observation_preserves_ready_and_clears_stale_origin() {
        let activity = Activity {
            last_ready: Some(20),
            last_download: Some(10),
        };
        let newer = activity.with_download(Some(30));
        assert_eq!(newer.latest(), Some(30));
        assert_eq!(newer.last_ready, Some(20));
        assert_eq!(newer.with_download(None).latest(), Some(20));
        assert_eq!(Activity::default().with_download(None).latest(), None);
    }

    #[test]
    fn filters_and_sorts() {
        let groups = vec![sample("Z", 100, 15), sample("A", 200, 7)];
        let favorites = BTreeSet::from([identity(&groups[0])]);
        assert_eq!(
            visible(
                &groups,
                "qwen q4_k_m",
                &favorites,
                false,
                Sort::Name,
                &BTreeMap::new()
            ),
            vec![0]
        );
        assert_eq!(
            visible(
                &groups,
                "",
                &favorites,
                false,
                Sort::SizeDescending,
                &BTreeMap::new()
            ),
            vec![1, 0]
        );
        assert_eq!(
            visible(&groups, "", &favorites, true, Sort::Name, &BTreeMap::new()),
            vec![0]
        );
        assert_eq!(quantization(Some(999)), "Type 999");
    }
}
