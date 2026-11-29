# Offline harness acceptance (Chat Completions)

Use `python3 tests/harness_fixture.py --self-test` for regression and `python3 tests/harness_fixture.py` to start a deterministic loopback fixture. It prints an ephemeral base URL. The exact model ID is `llamancer-fixture/model`. The fixture does not execute tools or reach the network beyond localhost.

For a real harness acceptance test use a pinned binary, temporary home, empty XDG directories, disposable project and independently enforced network isolation. Never copy personal authentication or project files into the fixture. Test exact model selection, streamed arguments, tool result correlation and no unapproved egress before enabling an adapter. The fixture is not itself an egress sandbox.

OpenCode current documentation (reviewed 2026-11-29) describes a newer provider schema using `providers`, `package`, `settings.baseURL` and `modelID`. Its V1 migration guide describes the earlier configuration keys. Do not assume interchangeability. Version-pinned schema, policy precedence and native launch still need validation.
- https://opencode.ai/docs/models/
- https://opencode.ai/docs/config/
- https://opencode.ai/docs/migrate-v1/

The fixture tests Chat Completions only, not Responses, Hermes native behavior, or real model quality. No harness binary was run during fixture development.
