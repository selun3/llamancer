# Harness compatibility research — initial evidence

Status: research draft (2026-11-29). Tracks #142, #150–#152. No new supported harness is declared by this document. Upstream documentation is not an installed-version or end-to-end test. Pin exact versions and revisions before reporting verification.

## Initial matrix

| Harness | Current evidence / candidate route | Outstanding gate |
| --- | --- | --- |
| OMP / Pi | Existing Llamancer adapters; preserve behavior | Regression and team capability checks for installed versions |
| OpenCode 2.x only | Native V2 `providers` / `package` / `settings`, using `@opencode/ai/providers/openai-compatible` for Chat Completions; explicit model mapping via `modelID` | Version gate, scoped configuration, exact model, tool stream, no unintended remote activity |
| Hermes Agent | Official docs describe custom OpenAI-compatible endpoints and local llama.cpp | Scoped profile, auxiliary providers/fallbacks, tool stream, session and daemon isolation |
| Codex CLI | Official docs describe noninteractive CLI, SDK and App Server; Responses-based provider integration needs verification for local endpoint | Pin version, Responses events, approvals, model compatibility, no silent fallback |
| Claude Code | Official docs discuss gateway configuration and authentication | Verify supported protocol/auth and local compatibility; do not presume OpenAI Chat Completions works |
| Aider | Official docs describe OpenAI-compatible endpoints | Exact model mapping, scoped config, no implicit commits, data egress |
| Goose | Official docs describe local inference and multiple providers | Exact externally managed llama.cpp endpoint, tools, sessions and isolation |
| OpenClaw | Hugging Face describes local agent use | Separate persistent gateway/service lifecycle and security decision |

Sources (living documentation, not version pins):
- https://opencode.ai/docs/models/ and https://opencode.ai/docs/providers
- https://opencode.ai/docs/migrate-v1/ and https://opencode.ai/docs/policies/ (native V2 configuration and provider policy semantics)
- https://hermes-agent.nousresearch.com/docs/integrations/providers and https://hermes-agent.nousresearch.com/docs/user-guide/features/fallback-providers
- https://developers.openai.com/blog/codex-as-a-platform and https://developers.openai.com/siwc/token-sharing-open-source/codex-app-server
- https://code.claude.com/docs/en/settings and https://code.claude.com/docs/en/claude-code-on-the-web
- https://aider.chat/docs/llms/openai-compat.html
- https://block.github.io/goose/
- https://huggingface.co/docs/hub/en/agents-local

## Version and executable evidence — 2026-11-29

| Harness | Version selected from upstream | Executable evidence |
| --- | --- | --- |
| OpenCode V2 | npm `@opencode/cli@2.2.6` | Linux hosted CI ran the actual binary using the generated candidate config in a fresh home and project, with only loopback network access and tools denied. The fixture requires the exact requested model ID and returned `FIXTURE_OK`. |
| Hermes Agent | [v0.23.5](https://github.com/NousResearch/hermes-agent/releases/tag/v0.23.5) | Pending |
| Codex CLI | [rust-v0.172.0](https://github.com/openai/codex/releases/tag/rust-v0.172.0) | Pending |
| Claude Code | [v2.1.332](https://github.com/anthropics/claude-code/releases/tag/v2.1.332) | Pending |
| Aider | [v0.86.0](https://github.com/Aider-AI/aider/releases/tag/v0.86.0) | Pending |
| Goose | [v1.61.1](https://github.com/aaif-goose/goose/releases/tag/v1.61.1) | Pending |
| OpenClaw | [v2026.11.12](https://github.com/openclaw/openclaw/releases/tag/v2026.11.12) | Pending |

The [pinned text run](https://github.com/selun3/llamancer/actions/runs/46277101289) was followed by [executable acceptance of explicit session resume, an authenticated streamed local file read and policy denial](https://github.com/selun3/llamancer/actions/runs/46281112439). Each check used a synthetic endpoint and OS network isolation. Production launch-time isolation, config precedence, and auxiliary routing need separate acceptance before enabling OpenCode from the UI. New adapters remain disabled.

## Proposed contract

For each adapter record executable identity and version, configuration precedence, protocol and endpoint, selected model identifier, context/tool capability, credential mechanism, project directory, session and cancellation semantics, ownership, and separate evidence status for each feature. A discovered executable is not proof of compatibility.

Use a local fixture server with deterministic model discovery and synthetic tool calls. Cover Chat Completions and Responses independently; add Messages only if required and supported. Assertions: exact model and endpoint, correct tool call IDs and stream termination, no unapproved provider fallback, bounded timeout, invalid/malformed response behavior, credentials never in args/logs, no global configuration change. Test actual harness binaries in isolated home/config and a temporary Git project; enforce network isolation rather than merely assuming a local base URL prevents telemetry or auxiliary provider calls. No external paid requests or user project contents.

## Decision gates

1. OpenCode V2 and Hermes are first candidates for direct local launch; Aider is a low-complexity alternative to evaluate. OpenCode V1 is out of scope by maintainer decision. Do not emit legacy V1 configuration or maintain a fallback adapter. Check the executable version before enabling any launch and document exact tested V2 releases. V2 config isolation, provider policies, auxiliary agents and egress still require runtime evidence.
2. Codex basic launch and programmatic App Server are distinct tasks. Prove the actual protocol on pinned versions.
3. Claude Code and Goose remain capability-gated. Avoid implementing a general protocol translator without evidence of need.
4. OpenClaw stays experimental. No gateway installs or lifecycle management as a side effect of launching a coding agent.
5. Cross-harness teams require structured task/session events, cancellation, permission enforcement and worktree isolation. A common MCP interface alone is not a delegation protocol. Prefer OMP-native teams first (#133).

## UX candidate

Keep OMP default. Settings lists installed and candidate harnesses separately, with version and installation guidance. Run selects compatible harness/model/project, shows why unavailable combinations cannot run, and never switches to cloud implicitly. Project defaults and advanced team features remain optional.

## Open work

- [ ] Record exact upstream version and installed version for every tested harness.
- [ ] Add offline fixture and protocol regression tests.
- [ ] Test scoped config, authentication and egress on actual binaries.
- [ ] Run small-model smoke tests and Kitty interaction on Linux; validate ROCm/Vulkan on Andromeda when available.
- [ ] Produce ADR with go/no-go per adapter and cross-harness workflow.

The version table records the source and extent of the evidence. No paid provider calls were used.
