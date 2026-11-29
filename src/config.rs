//! Versioned application settings and atomic persistence.
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

/// Last explicitly requested local model observed ready for a project.
/// This records launch preferences, not an agent conversation or credentials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectPreference {
    pub model: PathBuf,
    pub backend: String,
    pub device: String,
    pub harness: Option<String>,
    pub ready_at: Option<u64>,
    pub profile: crate::models::profile::Profile,
}

impl ProjectPreference {
    fn validate(&self) -> io::Result<()> {
        if !self.model.is_absolute() || self.backend.is_empty() {
            return Err(io::Error::other("Invalid project model or backend"));
        }
        self.profile.validate()
    }
}

/// Explicitly restored project/model settings, separate from last-ready history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectProfileOverride {
    pub model: PathBuf,
    pub profile: crate::models::profile::Profile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendSelection {
    pub binary: String,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub theme: String,
    pub icon_mode: crate::ui::icons::Mode,
    pub model_roots: Vec<PathBuf>,
    pub download_root: Option<PathBuf>,
    pub download_transport: crate::downloads::Transport,
    pub model_imports: Vec<PathBuf>,
    pub hidden_models: BTreeSet<PathBuf>,
    pub default_agent: String,
    pub agent_terminal: crate::agents::TerminalMode,
    pub endpoint: String,
    pub api_key_file: Option<PathBuf>,
    pub server_binary: String,
    pub device: String,
    pub previous_backend: Option<BackendSelection>,
    pub custom_agent: String,
    pub custom_agent_args: Vec<String>,
    pub project_dir: Option<PathBuf>,
    pub workspace_root: Option<PathBuf>,
    pub project_preferences: BTreeMap<PathBuf, ProjectPreference>,
    pub project_profile_overrides: BTreeMap<PathBuf, ProjectProfileOverride>,
    pub favorites: BTreeSet<PathBuf>,
    pub model_activity: BTreeMap<PathBuf, crate::models::library::Activity>,
    pub benchmarks: Vec<crate::benchmark::Record>,
    pub default_context: Option<u32>,
    pub profiles: BTreeMap<PathBuf, crate::models::profile::Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 1,
            theme: "dracula".into(),
            icon_mode: Default::default(),
            model_roots: Vec::new(),
            download_root: None,
            download_transport: Default::default(),
            model_imports: Vec::new(),
            hidden_models: BTreeSet::new(),
            default_agent: "omp".into(),
            agent_terminal: Default::default(),
            endpoint: "http://127.0.0.1:8080".into(),
            api_key_file: None,
            server_binary: "llama-server".into(),
            device: "auto".into(),
            previous_backend: None,
            custom_agent: String::new(),
            custom_agent_args: Vec::new(),
            project_dir: None,
            workspace_root: None,
            project_preferences: BTreeMap::new(),
            project_profile_overrides: BTreeMap::new(),
            favorites: BTreeSet::new(),
            model_activity: BTreeMap::new(),
            benchmarks: Vec::new(),
            default_context: None,
            profiles: BTreeMap::new(),
        }
    }
}

pub fn config_dir() -> io::Result<PathBuf> {
    if let Some(root) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(root.join("llamancer"));
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is unavailable"))?;
    Ok(home.join(".config/llamancer"))
}

/// Read bounded, ordinary local state files without blocking on substituted
/// FIFOs or following a final-component symlink. User-created regular files
/// may be world-readable, but must not be writable by other users.
pub(crate) const MAX_STATE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) fn read_state(path: &Path, limit: u64) -> io::Result<String> {
    use std::{
        io::Read,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o022 != 0
    {
        return Err(io::Error::other(
            "Unsafe local state file; use a regular user-owned file not writable by others",
        ));
    }
    if meta.len() > limit {
        return Err(io::Error::other("Local state exceeds size limit"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("Local state exceeds size limit"));
    }
    String::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Local state is not UTF-8"))
}
pub(crate) fn check_state_size(contents: &str) -> io::Result<()> {
    if contents.len() as u64 > MAX_STATE_BYTES {
        return Err(io::Error::other("Local state exceeds size limit"));
    }
    Ok(())
}

impl Config {
    /// Remember a previous receipt-backed backend only after explicit selection.
    pub fn select_backend(&mut self, binary: String, device: String, previous_verified: bool) {
        if self.server_binary != binary || self.device != device {
            self.previous_backend = previous_verified.then(|| BackendSelection {
                binary: self.server_binary.clone(),
                device: self.device.clone(),
            });
            self.server_binary = binary;
            self.device = device;
        }
    }

    /// Look up only the exact project; never inherit another project's record.
    pub fn saved_project(&self, project: &Path) -> Option<&ProjectPreference> {
        self.project_preferences.get(project)
    }

    /// Conservatively protect explicit projector dependencies, even if a file
    /// is currently absent from its original path (quarantined).
    pub fn uses_projector(&self, paths: &[PathBuf]) -> bool {
        self.profiles
            .values()
            .chain(self.project_preferences.values().map(|p| &p.profile))
            .chain(self.project_profile_overrides.values().map(|p| &p.profile))
            .filter_map(|profile| profile.engine.projector.as_deref())
            .map(Path::new)
            .any(|reference| {
                paths.iter().any(|path| {
                    path == reference
                        || reference
                            .canonicalize()
                            .is_ok_and(|resolved| resolved == *path)
                        || path
                            .file_name()
                            .is_some_and(|name| Some(name) == reference.file_name())
                })
            })
    }

    pub fn restore_project_profile(&mut self, project: &Path) -> io::Result<()> {
        let saved = self
            .saved_project(project)
            .cloned()
            .ok_or_else(|| io::Error::other("No saved profile for project"))?;
        saved.validate()?;
        self.project_profile_overrides.insert(
            project.to_owned(),
            ProjectProfileOverride {
                model: saved.model,
                profile: saved.profile,
            },
        );
        Ok(())
    }

    pub fn project_profile_active(&self, model: &Path) -> bool {
        self.project_dir
            .as_ref()
            .and_then(|project| self.project_profile_overrides.get(project))
            .is_some_and(|entry| entry.model == model)
    }

    pub fn stored_profile(&self, model: &Path) -> Option<&crate::models::profile::Profile> {
        if self.project_profile_active(model) {
            return self
                .project_dir
                .as_ref()
                .and_then(|project| self.project_profile_overrides.get(project))
                .map(|entry| &entry.profile);
        }
        self.profiles.get(model)
    }

    pub fn stored_profile_mut(&mut self, model: PathBuf) -> &mut crate::models::profile::Profile {
        if self.project_profile_active(&model) {
            if let Some(entry) = self
                .project_dir
                .as_ref()
                .and_then(|project| self.project_profile_overrides.get_mut(project))
            {
                return &mut entry.profile;
            }
        }
        self.profiles.entry(model).or_default()
    }

    pub fn effective_profile(
        &self,
        g: &crate::models::group::Group,
    ) -> crate::models::profile::Profile {
        let mut p = self
            .stored_profile(&crate::models::library::identity(g))
            .cloned()
            .unwrap_or_default();
        p.engine.context_size = p.engine.context_size.or(self.default_context);
        p.with_model_defaults(g, self.default_agent == "omp")
    }
    fn validate_project_preferences(&self) -> io::Result<()> {
        for (project, preference) in &self.project_preferences {
            if !project.is_absolute() {
                return Err(io::Error::other("Invalid project preference path"));
            }
            preference.validate()?;
        }
        for (project, entry) in &self.project_profile_overrides {
            if !project.is_absolute() || !entry.model.is_absolute() {
                return Err(io::Error::other("Invalid project profile path"));
            }
            entry.profile.validate()?;
        }
        Ok(())
    }
    fn validate_context(&self) -> io::Result<()> {
        if self
            .default_context
            .is_some_and(|n| n == 0 || n > i32::MAX as u32)
        {
            return Err(io::Error::other("Invalid default context"));
        }
        Ok(())
    }
    pub fn scan_roots(&self) -> Vec<PathBuf> {
        self.model_roots
            .iter()
            .chain(&self.model_imports)
            .cloned()
            .collect()
    }
    pub fn filter_groups(
        &self,
        groups: Vec<crate::models::group::Group>,
    ) -> Vec<crate::models::group::Group> {
        groups
            .into_iter()
            .filter(|g| {
                !self
                    .hidden_models
                    .contains(&crate::models::library::identity(g))
            })
            .collect()
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let contents = match read_state(path, MAX_STATE_BYTES) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let config: Self =
            toml::from_str(&contents).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if config.schema_version != 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Unsupported configuration schema",
            ));
        }
        config.validate_context()?;
        config.validate_project_preferences()?;
        crate::llama::client::endpoint(&config.endpoint)?;
        for profile in config.profiles.values() {
            profile.validate()?;
        }
        crate::benchmark::validate(&config.benchmarks)?;
        Ok(config)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        self.validate_context()?;
        self.validate_project_preferences()?;
        crate::benchmark::validate(&self.benchmarks)?;
        for profile in self.profiles.values() {
            profile.validate()?;
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        let contents = toml::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        check_state_size(&contents)?;
        tmp.write_all(contents.as_bytes())?;
        tmp.as_file().sync_all()?;
        tmp.persist(path).map_err(|e| e.error)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn state_rejects_symlinks_fifos_and_oversized_files() {
        use std::{
            ffi::CString,
            os::unix::{
                ffi::OsStrExt,
                fs::{symlink, PermissionsExt},
            },
        };
        let dir = tempfile::tempdir().unwrap();
        let regular = dir.path().join("regular");
        fs::write(&regular, "fixture").unwrap();
        assert_eq!(read_state(&regular, 32).unwrap(), "fixture");
        assert!(read_state(&regular, 3).is_err());
        let link = dir.path().join("link");
        symlink(&regular, &link).unwrap();
        assert!(read_state(&link, 32).is_err());
        let fifo = dir.path().join("fifo");
        let name = CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert!(read_state(&fifo, 32).is_err());
        fs::set_permissions(&regular, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(read_state(&regular, 32).is_err());
    }
    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut c = Config::load(&path).unwrap();
        c.model_roots.push("/models".into());
        c.favorites.insert("/models/favorite.gguf".into());
        c.model_activity.insert(
            "/models/favorite.gguf".into(),
            crate::models::library::Activity {
                last_ready: Some(1234),
                last_download: Some(1200),
            },
        );
        let mut profile = crate::models::profile::Profile::default();
        profile.engine.context_size = Some(32768);
        profile.generation.temperature = Some(0.2);
        c.profiles
            .insert("/models/favorite.gguf".into(), profile.clone());
        c.project_preferences.insert(
            "/projects/demo".into(),
            ProjectPreference {
                model: "/models/favorite.gguf".into(),
                backend: "llama-server".into(),
                device: "auto".into(),
                harness: Some("omp".into()),
                ready_at: Some(1234),
                profile,
            },
        );
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
    }
    #[test]
    fn projector_dependencies_include_saved_project_profiles() {
        let mut c = Config::default();
        let mut profile = crate::models::profile::Profile::default();
        profile.engine.projector = Some("/models/mmproj.gguf".into());
        c.profiles
            .insert("/models/model.gguf".into(), profile.clone());
        assert!(c.uses_projector(&["/models/mmproj.gguf".into()]));
        assert!(c.uses_projector(&["/alias/mmproj.gguf".into()]));
        assert!(!c.uses_projector(&["/models/other.gguf".into()]));
        c.profiles.clear();
        c.project_preferences.insert(
            "/projects/test".into(),
            ProjectPreference {
                model: "/models/model.gguf".into(),
                backend: "llama-server".into(),
                device: "auto".into(),
                harness: None,
                ready_at: None,
                profile,
            },
        );
        assert!(c.uses_projector(&["/models/mmproj.gguf".into()]));
        c.restore_project_profile(Path::new("/projects/test"))
            .unwrap();
        c.project_preferences.clear();
        assert!(c.uses_projector(&["/models/mmproj.gguf".into()]));
    }

    #[test]
    fn backend_selection_preserves_only_verified_previous_and_swaps_on_rollback() {
        let mut c = Config::default();
        c.select_backend("/managed/one".into(), "GPU0".into(), false);
        assert!(c.previous_backend.is_none());
        c.select_backend("/managed/two".into(), "GPU1".into(), true);
        assert_eq!(c.previous_backend.as_ref().unwrap().binary, "/managed/one");
        c.select_backend("/managed/one".into(), "GPU0".into(), true);
        assert_eq!(c.previous_backend.as_ref().unwrap().binary, "/managed/two");
        let copy = c.clone();
        c.select_backend("/managed/one".into(), "GPU0".into(), true);
        assert_eq!(c, copy);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
    }

    #[test]
    fn project_records_are_exact_and_independent() {
        let mut c = Config::default();
        let first = PathBuf::from("/projects/first");
        let second = PathBuf::from("/projects/second");
        let pref = ProjectPreference {
            model: "/models/first.gguf".into(),
            backend: "llama-server".into(),
            device: "auto".into(),
            harness: Some("omp".into()),
            ready_at: Some(1234),
            profile: Default::default(),
        };
        c.project_preferences.insert(first.clone(), pref.clone());
        let mut another = pref.clone();
        another.model = "/models/second.gguf".into();
        c.project_preferences
            .insert(second.clone(), another.clone());
        assert_eq!(c.saved_project(&first), Some(&pref));
        assert_eq!(c.saved_project(&second), Some(&another));
        assert!(c
            .saved_project(Path::new("/projects/first/child"))
            .is_none());
        c.project_preferences.remove(&first);
        assert!(c.saved_project(&first).is_none());
        assert_eq!(c.saved_project(&second), Some(&another));
    }

    #[test]
    fn restored_profile_is_project_and_model_scoped_and_editable() {
        let mut c = Config::default();
        let project = PathBuf::from("/projects/one");
        let model = PathBuf::from("/models/test.gguf");
        let mut profile = crate::models::profile::Profile::default();
        profile.engine.context_size = Some(8192);
        c.project_preferences.insert(
            project.clone(),
            ProjectPreference {
                model: model.clone(),
                backend: "llama-server".into(),
                device: "auto".into(),
                harness: None,
                ready_at: None,
                profile,
            },
        );
        c.profiles
            .entry(model.clone())
            .or_default()
            .engine
            .context_size = Some(4096);
        c.restore_project_profile(&project).unwrap();
        assert_eq!(
            c.stored_profile(&model).unwrap().engine.context_size,
            Some(4096)
        );
        c.project_dir = Some(project.clone());
        assert_eq!(
            c.stored_profile(&model).unwrap().engine.context_size,
            Some(8192)
        );
        c.stored_profile_mut(model.clone()).engine.context_size = Some(16384);
        assert_eq!(
            c.profiles.get(&model).unwrap().engine.context_size,
            Some(4096)
        );
        assert!(c.stored_profile(Path::new("/models/other.gguf")).is_none());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        c.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), c);
        c.project_dir = Some("/projects/two".into());
        assert_eq!(
            c.stored_profile(&model).unwrap().engine.context_size,
            Some(4096)
        );
        c.project_dir = Some(project.clone());
        c.project_profile_overrides.remove(&project);
        assert_eq!(
            c.stored_profile(&model).unwrap().engine.context_size,
            Some(4096)
        );
    }

    #[test]
    fn rejects_bad_schema_and_preserves_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "schema_version = 99").unwrap();
        assert!(Config::load(&path).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "schema_version = 99");
    }
}
