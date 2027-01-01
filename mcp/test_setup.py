"""Regression tests for printferry-mcp setup and registration."""

import json
import os
import stat
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

import pytest


def _load_mod():
    sys.path.insert(0, str(Path(__file__).parent))
    import importlib
    import printferry_mcp as mod
    return importlib.reload(mod)


def _fake_claude_script(log_path: Path) -> str:
    """Fake claude that rejects unknown options and tracks an MCP registry."""
    return f'''\
#!/usr/bin/env python3
import json, os, sys

log = "{log_path}"
registry = "{log_path}.registry"

args = sys.argv[1:]
with open(log, "a") as f:
    json.dump(args, f)
    f.write("\\n")

if len(args) < 2 or args[0] != "mcp":
    print("unknown command", file=sys.stderr)
    sys.exit(1)

sub = args[1]

# Load registry
entries = {{}}
if os.path.exists(registry):
    with open(registry) as f:
        entries = json.load(f)

if sub == "add":
    name = args[2] if len(args) > 2 else None
    if not name:
        sys.exit(1)
    if name in entries:
        print(f"Server '{{name}}' already exists", file=sys.stderr)
        sys.exit(1)
    entries[name] = args
    with open(registry, "w") as f:
        json.dump(entries, f)
    sys.exit(0)

elif sub == "remove":
    name = args[2] if len(args) > 2 else None
    entries.pop(name, None)
    with open(registry, "w") as f:
        json.dump(entries, f)
    sys.exit(0)

else:
    print(f"unknown subcommand: {{sub}}", file=sys.stderr)
    sys.exit(1)
'''


@pytest.fixture
def clean_home(tmp_path):
    """Provide a clean HOME with a fake claude binary."""
    home = tmp_path / "home"
    home.mkdir()
    bin_dir = home / "bin"
    bin_dir.mkdir()

    log = tmp_path / "claude_calls.jsonl"
    fake_claude = bin_dir / "claude"
    fake_claude.write_text(_fake_claude_script(log))
    fake_claude.chmod(0o755)

    env = os.environ.copy()
    env["HOME"] = str(home)
    env["PATH"] = f"{bin_dir}:{env['PATH']}"
    env.pop("PRINTFERRY_URL", None)
    env.pop("PRINTFERRY_TOKEN", None)
    env.pop("PRINTFERRY_TOKEN_FILE", None)

    return home, env, log


def _read_registry(log_path: Path) -> dict:
    reg_path = Path(f"{log_path}.registry")
    if reg_path.exists():
        return json.loads(reg_path.read_text())
    return {}


def test_register_uses_uvx_not_local_binary(clean_home):
    """The registered command must use uvx, not a local printferry-mcp path."""
    _home, env, log = clean_home
    mod = _load_mod()

    with patch.dict(os.environ, env, clear=True):
        result = mod._register_claude("http://localhost:8787")

    assert result is True
    registry = _read_registry(log)
    assert "printferry" in registry
    add_args = registry["printferry"]
    assert "uvx" in add_args
    assert "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" in add_args


def test_second_setup_updates_entry(clean_home):
    """Running setup with a different URL should replace the existing entry."""
    _home, env, log = clean_home
    mod = _load_mod()

    with patch.dict(os.environ, env, clear=True):
        result1 = mod._register_claude("http://old-host:8787")
    assert result1 is True

    registry = _read_registry(log)
    assert "PRINTFERRY_URL=http://old-host:8787" in registry["printferry"]

    with patch.dict(os.environ, env, clear=True), \
         patch("builtins.input", return_value="y"):
        result2 = mod._register_claude("http://new-host:8787")
    assert result2 is True

    registry = _read_registry(log)
    assert "PRINTFERRY_URL=http://new-host:8787" in registry["printferry"]


def test_register_declined_returns_none(clean_home):
    """Declining replacement returns None, not False."""
    _home, env, log = clean_home
    mod = _load_mod()

    with patch.dict(os.environ, env, clear=True):
        mod._register_claude("http://localhost:8787")

    with patch.dict(os.environ, env, clear=True), \
         patch("builtins.input", return_value="n"):
        result = mod._register_claude("http://localhost:8787")
    assert result is None


def test_save_token_atomic(tmp_path):
    """Token save must be atomic: a pre-existing 0644 file must end up 0600."""
    mod = _load_mod()

    config_dir = tmp_path / ".config" / "printferry"
    config_dir.mkdir(parents=True)
    token_path = config_dir / "token"
    token_path.write_text("old-token")
    token_path.chmod(0o644)

    with patch.object(mod, "CONFIG_DIR", config_dir), \
         patch.object(mod, "TOKEN_PATH", token_path):
        mod._save_token("new-token")

    assert token_path.read_text() == "new-token"
    mode = token_path.stat().st_mode & 0o777
    assert mode == 0o600, f"Expected 0600, got {oct(mode)}"


def test_error_messages_use_uvx():
    """All error messages should reference the full uvx command, not bare printferry-mcp."""
    mod = _load_mod()
    assert "uvx" in mod.UVX_SETUP
    assert "git+https://github.com/benitezhm/printferry@main" in mod.UVX_SETUP
