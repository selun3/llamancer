//! Stable harness identities and conservative integration inventory.
//!
//! This is a pure registry foundation, not a launch authorization mechanism.
//! Candidate entries must not be offered as runnable until their adapters and
//! version-specific protocol/credential checks are implemented.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntegrationStage {
    /// A launch adapter exists; individual configurations still need validation.
    ExistingAdapter,
    /// Research or implementation is pending; cannot be launched by this registry.
    Candidate,
    /// Different lifecycle or security model; requires a separate design.
    Experimental,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HarnessDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub executable: Option<&'static str>,
    pub stage: IntegrationStage,
}

pub const DEFAULT_HARNESS_ID: &str = "omp";

pub const HARNESSES: &[HarnessDescriptor] = &[
    HarnessDescriptor {
        id: "omp",
        label: "Oh My Pi",
        executable: Some("omp"),
        stage: IntegrationStage::ExistingAdapter,
    },
    HarnessDescriptor {
        id: "pi",
        label: "Pi (scoped adapter)",
        executable: Some("pi"),
        stage: IntegrationStage::ExistingAdapter,
    },
    HarnessDescriptor {
        id: "pi-native",
        label: "Pi (native)",
        executable: Some("pi"),
        stage: IntegrationStage::ExistingAdapter,
    },
    HarnessDescriptor {
        id: "custom",
        label: "Custom",
        executable: None,
        stage: IntegrationStage::ExistingAdapter,
    },
    HarnessDescriptor {
        id: "opencode",
        label: "OpenCode",
        executable: Some("opencode"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "hermes",
        label: "Hermes Agent",
        executable: Some("hermes"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "codex",
        label: "Codex CLI",
        executable: Some("codex"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "claude-code",
        label: "Claude Code",
        executable: Some("claude"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "goose",
        label: "Goose",
        executable: Some("goose"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "aider",
        label: "Aider",
        executable: Some("aider"),
        stage: IntegrationStage::Candidate,
    },
    HarnessDescriptor {
        id: "openclaw",
        label: "OpenClaw",
        executable: Some("openclaw"),
        stage: IntegrationStage::Experimental,
    },
];

pub fn find(id: &str) -> Option<&'static HarnessDescriptor> {
    HARNESSES.iter().find(|entry| entry.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    FoundOnPath,
    NotFound,
    RequiresConfiguration,
}

impl Presence {
    pub fn label(self) -> &'static str {
        match self {
            Self::FoundOnPath => "executable found",
            Self::NotFound => "executable not found",
            Self::RequiresConfiguration => "requires configuration",
        }
    }
}

impl IntegrationStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::ExistingAdapter => "existing adapter",
            Self::Candidate => "candidate (not enabled)",
            Self::Experimental => "experimental (not enabled)",
        }
    }
}

/// Discovery inspects metadata only. A binary found on PATH is not proof of
/// compatibility; it does not change integration stage or authorize launch.
pub fn inventory(
    mut executable: impl FnMut(&str) -> bool,
) -> Vec<(&'static HarnessDescriptor, Presence)> {
    HARNESSES
        .iter()
        .map(|descriptor| {
            let presence = match descriptor.executable {
                Some(name) if executable(name) => Presence::FoundOnPath,
                Some(_) => Presence::NotFound,
                None => Presence::RequiresConfiguration,
            };
            (descriptor, presence)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn discovery_does_not_promote_candidate_or_run_custom_executable() {
        let mut seen = Vec::new();
        let entries = inventory(|name| {
            seen.push(name.to_owned());
            matches!(name, "omp" | "opencode")
        });
        assert_eq!(entries.len(), HARNESSES.len());
        assert!(!seen.iter().any(|name| name == "custom"));
        let (descriptor, presence) = entries
            .iter()
            .find(|(d, _)| d.id == "opencode")
            .unwrap();
        assert_eq!(*presence, Presence::FoundOnPath);
        assert_eq!(descriptor.stage, IntegrationStage::Candidate);
        assert!(entries.iter().any(|(d, p)| {
            d.id == "hermes" && *p == Presence::NotFound
        }));
        assert!(entries.iter().any(|(d, p)| {
            d.id == "custom" && *p == Presence::RequiresConfiguration
        }));
    }

    #[test]
    fn stable_unique_ids_and_existing_default() {
        let mut seen = HashSet::new();
        for entry in HARNESSES {
            assert!(seen.insert(entry.id));
            assert!(!entry.id.is_empty());
            assert!(entry.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
            assert_eq!(find(entry.id), Some(entry));
        }
        assert_eq!(DEFAULT_HARNESS_ID, "omp");
        assert_eq!(
            find(DEFAULT_HARNESS_ID).unwrap().stage,
            IntegrationStage::ExistingAdapter
        );
    }

    #[test]
    fn new_harnesses_are_not_existing_adapters() {
        for id in [
            "opencode",
            "hermes",
            "codex",
            "claude-code",
            "goose",
            "aider",
        ] {
            assert_eq!(find(id).unwrap().stage, IntegrationStage::Candidate);
        }
        assert_eq!(
            find("openclaw").unwrap().stage,
            IntegrationStage::Experimental
        );
        assert!(find("unknown").is_none());
        assert!(find("OMP").is_none());
    }

    #[test]
    fn custom_does_not_claim_a_fixed_executable() {
        assert_eq!(find("custom").unwrap().executable, None);
        assert_eq!(find("pi").unwrap().executable, Some("pi"));
        assert_eq!(find("pi-native").unwrap().executable, Some("pi"));
    }
}
