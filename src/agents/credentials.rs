//! Private storage for optional provider API keys. No provider is activated here.
use super::team::{Provider, ProviderSpec, PROVIDERS};
use crate::huggingface::{
    cached_token, managed_directory, remove_named_token, save_named_token, valid_token,
};
use std::{io, path::Path};

fn spec(provider: Provider) -> io::Result<&'static ProviderSpec> {
    PROVIDERS
        .iter()
        .find(|p| p.provider == provider && p.credential_env.is_some())
        .ok_or_else(|| io::Error::other("Provider does not have a managed API key"))
}

pub fn save(root: &Path, provider: Provider, value: &str) -> io::Result<()> {
    save_named_token(root, spec(provider)?.id, value)
}

pub fn remove(root: &Path, provider: Provider) -> io::Result<()> {
    remove_named_token(root, spec(provider)?.id)
}

fn saved(root: &Path, provider: Provider) -> Option<String> {
    let id = spec(provider).ok()?.id;
    cached_token(&managed_directory(root, false).ok()?.join(id))
}

/// Explicit environment value takes precedence. A malformed override is not
/// silently replaced with a different credential.
pub fn resolve(root: &Path, provider: Provider) -> Option<String> {
    let environment = spec(provider).ok()?.credential_env?;
    match std::env::var(environment) {
        Ok(value) => valid_token(&value),
        Err(std::env::VarError::NotPresent) => saved(root, provider),
        Err(_) => None,
    }
}

pub fn status(root: &Path, provider: Provider) -> &'static str {
    let Ok(provider_spec) = spec(provider) else {
        return "Not applicable";
    };
    let Some(environment) = provider_spec.credential_env else {
        return "Not applicable";
    };
    match std::env::var(environment) {
        Ok(value) if valid_token(&value).is_some() => "Environment (not tested)",
        Ok(_) | Err(std::env::VarError::NotUnicode(_)) => "Invalid environment key",
        Err(std::env::VarError::NotPresent) if saved(root, provider).is_some() => {
            "Saved (not tested)"
        }
        Err(std::env::VarError::NotPresent) => "Not configured",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_files_are_independent_private_and_not_hub_tokens() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        crate::huggingface::save_managed_token(root.path(), "synthetic_hub").unwrap();
        save(root.path(), Provider::Gemini, "synthetic_google").unwrap();
        save(root.path(), Provider::DeepSeek, "synthetic_deepseek").unwrap();
        assert_eq!(
            saved(root.path(), Provider::Gemini).as_deref(),
            Some("synthetic_google")
        );
        assert_eq!(
            saved(root.path(), Provider::DeepSeek).as_deref(),
            Some("synthetic_deepseek")
        );
        assert_eq!(
            std::fs::metadata(root.path().join("credentials/gemini"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(save(root.path(), Provider::Custom, "invalid").is_err());
        assert!(save(root.path(), Provider::Gemini, "invalid token").is_err());
        remove(root.path(), Provider::Gemini).unwrap();
        assert!(saved(root.path(), Provider::Gemini).is_none());
        assert_eq!(
            saved(root.path(), Provider::DeepSeek).as_deref(),
            Some("synthetic_deepseek")
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("credentials/huggingface")).unwrap(),
            "synthetic_hub"
        );
    }
}
