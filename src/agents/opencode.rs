//! Candidate OpenCode V2 config generator. Not a runtime launch authorization.
use serde_json::{json, Value};
use std::{io, net::IpAddr};

pub const MODEL_ALIAS: &str = "llamancer-local/selected";
pub const MIN_VERSION: (u32, u32, u32) = (2, 2, 6);

/// Exact stable three-part version from a separately captured --version result.
/// Reject prereleases, legacy versions and unreviewed major versions.
pub fn supported_schema_version(output: &str) -> bool {
    let mut parts = output.trim().split('.');
    let parse = |part: Option<&str>| -> Option<u32> {
        let part = part?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let (Some(major), Some(minor), Some(patch)) = (
        parse(parts.next()),
        parse(parts.next()),
        parse(parts.next()),
    ) else {
        return false;
    };
    parts.next().is_none() && major == 2 && (major, minor, patch) >= MIN_VERSION
}

/// Generate a native V2 policy/config document without secrets or network calls.
/// Limits must be observed or deliberately chosen, not guessed by this adapter.
/// The provider policy is not an OS-level network sandbox. Do not enable launch
/// before verifying config precedence, auxiliary agents and egress on a pinned release.
pub fn local_config(
    version: &str,
    base: &str,
    model: &str,
    context: u32,
    output: u32,
    tools: bool,
    authenticated: bool,
) -> io::Result<Value> {
    if !supported_schema_version(version) {
        return Err(io::Error::other(
            "OpenCode stable 2.2.6 or later 2.x required",
        ));
    }
    let mut url = crate::llama::client::endpoint(base)?;
    let literal_loopback = url.host_str().is_some_and(|host| {
        host.trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    });
    if !literal_loopback {
        return Err(io::Error::other(
            "OpenCode local candidate requires a numeric loopback endpoint",
        ));
    }
    if model.trim().is_empty()
        || model.len() > 4096
        || model.chars().any(char::is_control)
        || context < 128
        || output == 0
        || output >= context
    {
        return Err(io::Error::other("Invalid model ID or model limits"));
    }
    url.set_path("/v1");
    let mut settings = json!({"baseURL": url.to_string()});
    if authenticated {
        settings["apiKey"] = json!("{env:LLAMANCER_API_KEY}");
    }
    Ok(json!({
        "model": MODEL_ALIAS,
        "agents": { "title": { "model": MODEL_ALIAS }, "summary": { "model": MODEL_ALIAS } },
        "providers": {
            "llamancer-local": {
                "name": "Llamancer local",
                "package": "@opencode/ai/providers/openai-compatible",
                "settings": settings,
                "models": {
                    "selected": {
                        "modelID": model,
                        "name": model,
                        "capabilities": { "tools": tools, "input": ["text"], "output": ["text"] },
                        "limit": { "context": context, "output": output }
                    }
                }
            }
        },
        "policies": [
            {"action":"provider.use","resource":"*","effect":"deny"},
            {"action":"provider.use","resource":"llamancer-local","effect":"allow"},
            {"action":"integration.connect","resource":"*","effect":"deny"},
            {"action":"mcp.use","resource":"*","effect":"deny"},
            {"action":"websearch.use","resource":"*","effect":"deny"},
            {"action":"tool.use","resource":"webfetch:*","effect":"deny"}
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_stable_v2_with_policy_support() {
        for version in ["1.9.0", "2.2.5", "3.0.0", "2.3.0-beta", "2.3", "garbage"] {
            assert!(!supported_schema_version(version));
        }
        assert!(supported_schema_version("2.2.6\n"));
        assert!(supported_schema_version("2.10.0"));
    }
    #[test]
    fn exact_model_alias_limits_and_no_secret() {
        let config = local_config(
            "2.2.6",
            "http://127.0.0.1:8080/v1",
            "owner/model#literal",
            32768,
            4096,
            true,
            true,
        )
        .unwrap();
        let provider = &config["providers"]["llamancer-local"];
        assert_eq!(config["model"], MODEL_ALIAS);
        assert_eq!(
            provider["models"]["selected"]["modelID"],
            "owner/model#literal"
        );
        assert_eq!(provider["settings"]["baseURL"], "http://127.0.0.1:8080/v1");
        assert_eq!(provider["settings"]["apiKey"], "{env:LLAMANCER_API_KEY}");
        assert_eq!(provider["models"]["selected"]["limit"]["context"], 32768);
        assert_eq!(config["policies"][0]["effect"], "deny");
        assert_eq!(config["policies"][1]["resource"], "llamancer-local");
        assert!(config.get("provider").is_none());
    }
    #[test]
    fn refuses_remote_and_invalid_parameters() {
        for base in [
            "https://example.com",
            "http://localhost:8080",
            "http://192.168.1.1",
            "http://127.0.0.1:8080/?token=secret",
        ] {
            assert!(local_config("2.2.6", base, "model", 4096, 1024, true, false).is_err());
        }
        assert!(local_config(
            "2.2.6",
            "http://[::1]:8080",
            "model",
            4096,
            4096,
            true,
            false
        )
        .is_err());
        assert!(local_config(
            "2.2.6",
            "http://[::1]:8080",
            "bad\nmodel",
            4096,
            1024,
            true,
            false
        )
        .is_err());
        assert!(local_config(
            "2.2.6",
            "http://[::1]:8080",
            "model",
            4096,
            1024,
            true,
            false
        )
        .is_ok());
    }
}
