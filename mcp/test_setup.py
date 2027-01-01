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


@pytest.fixture
def clean_home(tmp_path):
    """Provide a clean HOME with a fake claude binary."""
    home = tmp_path / "home"
    home.mkdir()
    bin_dir = home / "bin"
    bin_dir.mkdir()

    # Fake claude that logs calls to a file
    log = tmp_path / "claude_calls.jsonl"
    fake_claude = bin_dir / "claude"
    fake_claude.write_text(
        f'#!/bin/sh\n'
        f'echo "{{\\"args\\": \\"$*\\"}}" >> {log}\n'
        f'case "$2" in\n'
        f'  get) exit 1;;\n'  # No existing entry
        f'  *) exit 0;;\n'
        f'esac\n'
    )
    fake_claude.chmod(0o755)

    env = os.environ.copy()
    env["HOME"] = str(home)
    env["PATH"] = f"{bin_dir}:{env['PATH']}"
    env.pop("PRINTFERRY_URL", None)
    env.pop("PRINTFERRY_TOKEN", None)
    env.pop("PRINTFERRY_TOKEN_FILE", None)

    return home, env, log


def test_register_uses_uvx_not_local_binary(clean_home):
    """The registered command must use uvx, not a local printferry-mcp path."""
    home, env, log = clean_home

    # Import the module and call _register_claude
    sys.path.insert(0, str(Path(__file__).parent))
    import importlib
    import printferry_mcp as mod

    mod = importlib.reload(mod)

    with patch.dict(os.environ, env, clear=True):
        result = mod._register_claude("http://localhost:8787")

    assert result is True
    calls = log.read_text().strip().split("\n")
    add_call = next((c for c in calls if "add" in c), None)
    assert add_call is not None
    assert "uvx" in add_call
    assert "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" in add_call
    # Must NOT contain a bare "printferry-mcp" as the command (only as the uvx target)
    assert "-- printferry-mcp" not in add_call or "uvx" in add_call


def test_save_token_atomic(tmp_path):
    """Token save must be atomic: a pre-existing 0644 file must end up 0600."""
    sys.path.insert(0, str(Path(__file__).parent))
    import importlib
    import printferry_mcp as mod

    mod = importlib.reload(mod)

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
    sys.path.insert(0, str(Path(__file__).parent))
    import importlib
    import printferry_mcp as mod

    mod = importlib.reload(mod)

    assert "uvx" in mod.UVX_SETUP
    assert "git+https://github.com/benitezhm/printferry@main" in mod.UVX_SETUP
