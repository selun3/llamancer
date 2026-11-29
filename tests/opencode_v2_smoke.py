"""Opt-in real OpenCode V2 smoke; run only inside an isolated network namespace."""
import json
import os
import re
from pathlib import Path
import subprocess
import secrets
import socket
import sys
import tempfile
import threading

from harness_fixture import Fixture, Server, MODEL, TOOL_ID


class OpenCodeFixture(Fixture):
    def reply(self, messages, tools, streaming):
        if self.server.mode in {"text", "resume"}:
            if self.server.mode == "resume" and self.server.first_prompt in json.dumps(messages):
                if self.server.next_prompt in json.dumps(messages):
                    self.server.observed = True
            return super().reply(messages, tools, streaming)
        if self.headers.get("Authorization") != f"Bearer {self.server.token}":
            raise ValueError("Missing isolated fixture bearer")
        if not streaming:
            raise ValueError("Expected streamed tool exchange")
        results = [message for message in messages if message.get("role") == "tool"]
        if results:
            actual = next((message for message in results
                           if message.get("tool_call_id") == TOOL_ID), None)
            if actual is None:
                raise ValueError("Missing matching tool result")
            content = json.dumps(actual.get("content"))
            if self.server.mode == "read":
                if self.server.marker not in content:
                    raise ValueError("Expected contents of the synthetic file")
            elif self.server.marker in content or "policy" not in content.lower():
                raise ValueError("Expected a read denied by policy")
            self.server.observed = True
            return {"role": "assistant", "content": "FIXTURE_OK"}, "stop"
        if not any(tool.get("function", {}).get("name") == "read" for tool in tools):
            # Auxiliary requests without tools can return text, but cannot pass
            # the run because they do not produce the expected tool result.
            return super().reply(messages, tools, streaming)
        arguments = json.dumps({"path": str(self.server.source)})
        return {"role": "assistant", "content": None, "tool_calls": [
            {"id": TOOL_ID, "type": "function", "function": {
                "name": "read", "arguments": arguments}}
        ]}, "tool_calls"


def main():
    if len(sys.argv) != 3:
        raise SystemExit("Usage: opencode_v2_smoke.py ABSOLUTE_CLI ABSOLUTE_CONFIG_EXAMPLE")
    cli = Path(sys.argv[1]).resolve(strict=True)
    generator = Path(sys.argv[2]).resolve(strict=True)
    # Refuse unisolated runs. CI explicitly supplies only loopback interfaces.
    if {name for _, name in socket.if_nameindex()} != {"lo"}:
        raise SystemExit("Network namespace must contain loopback only")
    with tempfile.TemporaryDirectory(prefix="llamancer-opencode-") as temp:
        root = Path(temp)
        home = root / "home"
        config = home / ".config" / "opencode"
        config.mkdir(parents=True, mode=0o700)
        project = root / "project"
        project.mkdir()
        env = {"HOME": str(home), "PATH": os.environ["PATH"], "TERM": "dumb",
               "XDG_CONFIG_HOME": str(home / ".config"),
               "XDG_CACHE_HOME": str(home / ".cache"),
               "XDG_DATA_HOME": str(home / ".local/share"),
               "XDG_STATE_HOME": str(home / ".local/state"),
               "OPENCODE_DISABLE_PROJECT_CONFIG": "1", "NO_COLOR": "1"}
        version = subprocess.check_output([str(cli), "--version"], cwd=project,
                                          env=env, text=True, timeout=15).strip()
        if version not in {"2.2.6", "opencode v2.2.6"}:
            raise SystemExit(f"Unexpected OpenCode binary version: {version[:160]!r}; expected 2.2.6")
        version = "2.2.6"  # Normalize the exact pinned CLI banner, not other versions.
        source = project / "fixture.txt"
        marker = "FILE_" + secrets.token_hex(12)
        source.write_text(marker, encoding="utf-8")
        token = "fixture-" + secrets.token_hex(16)
        with Server(("127.0.0.1", 0), OpenCodeFixture) as server:
            server.source, server.marker, server.token = source, marker, token
            server.first_prompt = "Synthetic first turn " + secrets.token_hex(8)
            server.next_prompt = "Synthetic continuation " + secrets.token_hex(8)
            session_id = None
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                endpoint = f"http://127.0.0.1:{server.server_port}/v1"
                path = config / "opencode.json"
                for mode in ("text", "resume", "read", "deny"):
                    server.mode, server.observed = mode, False
                    tool_mode = mode in {"read", "deny"}
                    run_env = {**env, "LLAMANCER_API_KEY": token} if tool_mode else env
                    raw = subprocess.check_output(
                        [str(generator), version, endpoint, MODEL, "read" if tool_mode else "text"],
                        cwd=project, env=run_env, text=True, timeout=10)
                    candidate = json.loads(raw)
                    candidate["update"] = "disable"
                    candidate["policies"].append({"action": "tool.use", "resource": "*", "effect": "deny"})
                    if mode == "read":
                        # The tool policy is checked on the request and on its
                        # filesystem arguments. The per-agent permission limits
                        # reads to this standalone fixture's one known file.
                        candidate["policies"].append(
                            {"action": "tool.use", "resource": "read*", "effect": "allow"})
                        candidate["permissions"] = [
                            {"action": "read", "resource": "*", "effect": "deny"},
                            {"action": "read", "resource": "*fixture.txt", "effect": "allow"},
                        ]
                    path.write_text(json.dumps(candidate), encoding="utf-8")
                    path.chmod(0o600)
                    command = [str(cli), "run", "--standalone", "--model",
                               "llamancer-local/selected"]
                    prompt = "Read fixture.txt once."
                    if mode == "text":
                        command += ["--format", "json"]
                        prompt = server.first_prompt
                    elif mode == "resume":
                        command += ["--session", session_id]
                        prompt = server.next_prompt
                    result = subprocess.run([*command, prompt],
                                            cwd=project, env=run_env, text=True, timeout=75,
                                            capture_output=True)
                    if (result.returncode != 0 or "FIXTURE_OK" not in result.stdout
                            or (mode != "text" and not server.observed)):
                        output = (result.stdout + "\n" + result.stderr).replace(token, "[redacted]")
                        print(f"OpenCode {mode} fixture failed: {result.returncode}", output[-4000:])
                        raise SystemExit(1)
                    if mode == "text":
                        sessions = set(re.findall(r'"sessionID"\s*:\s*"(ses_[a-zA-Z0-9]+)"', result.stdout))
                        if len(sessions) != 1:
                            raise SystemExit("Expected the executable to report one session ID")
                        session_id = sessions.pop()
                    print(f"Pinned OpenCode {version} passed the loopback {mode} fixture")
            finally:
                server.shutdown()
                thread.join(timeout=5)


if __name__ == "__main__":
    main()
