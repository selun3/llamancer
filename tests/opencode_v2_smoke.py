"""Opt-in real OpenCode V2 smoke; run only inside an isolated network namespace."""
import json
import os
from pathlib import Path
import subprocess
import socket
import sys
import tempfile
import threading

from harness_fixture import Fixture, Server, MODEL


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
        with Server(("127.0.0.1", 0), Fixture) as server:
            thread = threading.Thread(target=server.serve_forever, daemon=True)
            thread.start()
            try:
                endpoint = f"http://127.0.0.1:{server.server_port}/v1"
                raw = subprocess.check_output([str(generator), version, endpoint, MODEL],
                                              cwd=project, env=env, text=True, timeout=10)
                candidate = json.loads(raw)
                candidate["update"] = "disable"
                candidate["policies"].append({"action": "tool.use", "resource": "*", "effect": "deny"})
                path = config / "opencode.json"
                path.write_text(json.dumps(candidate), encoding="utf-8")
                path.chmod(0o600)
                result = subprocess.run([str(cli), "run", "--standalone", "--model",
                                         "llamancer-local/selected", "Return FIXTURE_OK only."],
                                        cwd=project, env=env, text=True, timeout=75,
                                        capture_output=True)
                if result.returncode != 0 or "FIXTURE_OK" not in result.stdout:
                    # Synthetic prompt only; cap debug output and never dump environment.
                    print("OpenCode fixture failed:", result.returncode)
                    print((result.stdout + "\n" + result.stderr)[-4000:])
                    raise SystemExit(1)
                print("Pinned OpenCode 2.2.6 produced the loopback fixture reply")
            finally:
                server.shutdown()
                thread.join(timeout=5)


if __name__ == "__main__":
    main()
