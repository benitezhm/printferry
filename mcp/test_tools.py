"""Tests for MCP tool annotations and tool behaviour against a mock server."""

import asyncio
import hashlib
import json
import sys
import tempfile
from contextlib import asynccontextmanager
from pathlib import Path
from unittest.mock import patch

import httpx
import pytest

sys.path.insert(0, str(Path(__file__).parent))
import printferry_mcp as mod


# ---------------------------------------------------------------------------
# Annotations
# ---------------------------------------------------------------------------

def test_list_printers_annotations():
    tool = _find_tool("list_printers")
    ann = tool.annotations
    assert ann.read_only_hint is True
    assert ann.destructive_hint is False
    assert ann.idempotent_hint is True
    assert ann.open_world_hint is False


def test_print_document_annotations():
    tool = _find_tool("print_document")
    ann = tool.annotations
    assert ann.read_only_hint is False
    assert ann.destructive_hint is True
    assert ann.idempotent_hint is True
    assert ann.open_world_hint is False


def test_get_job_status_annotations():
    tool = _find_tool("get_job_status")
    ann = tool.annotations
    assert ann.read_only_hint is True
    assert ann.destructive_hint is False
    assert ann.idempotent_hint is True
    assert ann.open_world_hint is False


def _find_tool(name: str):
    for tool in mod.mcp._tool_manager.list_tools():
        if tool.name == name:
            return tool
    raise AssertionError(f"tool {name!r} not registered")


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

PRINTERS_RESPONSE = {
    "demo": True,
    "printers": [
        {
            "id": "Thermal",
            "name": "Thermal Printer",
            "availability": "accepting",
            "presets": [
                {"id": "label", "paper": "100 \u00d7 150 mm", "width_mm": 100.0, "height_mm": 150.0}
            ],
        }
    ],
    "max_pages": 20,
    "max_mib": 10,
    "max_copies": 10,
}

SUBMIT_RESPONSE = {
    "id": "abc123",
    "queue": "Thermal",
    "preset": "label",
    "copies": 1,
    "pages": 1,
    "submission": "accepted",
    "status": "queued",
}

STATUS_RESPONSE = {
    "id": "abc123",
    "queue": "Thermal",
    "preset": "label",
    "copies": 1,
    "pages": 1,
    "submission": "accepted",
    "status": "completed",
}

FIXTURE_PDF = Path(__file__).resolve().parent.parent / "fixtures" / "label.pdf"


@pytest.fixture
def env():
    return {
        "PRINTFERRY_URL": "http://localhost:9999",
        "PRINTFERRY_TOKEN": "test-token-abc",
    }


class FakeTransport(httpx.AsyncBaseTransport):
    def __init__(self, handler):
        self._handler = handler

    async def handle_async_request(self, request):
        return self._handler(request)


class MockClient(httpx.AsyncClient):
    """A real AsyncClient with a fake transport, usable as async context manager."""
    def __init__(self, handler):
        super().__init__(transport=FakeTransport(handler))


def _mock_client(handler):
    """Patch httpx.AsyncClient at the module level so `async with` works."""
    original = httpx.AsyncClient

    class Patched(MockClient):
        def __init__(self, **kwargs):
            super().__init__(handler)

    return patch.object(mod.httpx, "AsyncClient", Patched)


# ---------------------------------------------------------------------------
# list_printers
# ---------------------------------------------------------------------------

def test_list_printers_success(env):
    def handler(req):
        assert req.headers["authorization"] == "Bearer test-token-abc"
        return httpx.Response(200, json=PRINTERS_RESPONSE)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.list_printers())

    assert "Thermal Printer" in result
    assert "100 \u00d7 150 mm" in result
    assert "accepting" in result


def test_list_printers_missing_config():
    with patch.dict("os.environ", {}, clear=True), \
         patch.dict("os.environ", {"HOME": "/tmp"}, clear=False):
        result = asyncio.run(mod.list_printers())
    assert "PRINTFERRY_URL is not set" in result


def test_list_printers_auth_failure(env):
    def handler(req):
        return httpx.Response(401, json={"error": "unauthorized"})

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.list_printers())

    assert "Authentication failed" in result


# ---------------------------------------------------------------------------
# print_document
# ---------------------------------------------------------------------------

def test_print_document_success(env, tmp_path):
    pdf = tmp_path / "test.pdf"
    pdf.write_bytes(FIXTURE_PDF.read_bytes())
    call_count = {"printers": 0, "jobs": 0}

    def handler(req):
        if "/printers" in str(req.url):
            call_count["printers"] += 1
            return httpx.Response(200, json=PRINTERS_RESPONSE)
        if "/jobs" in str(req.url):
            call_count["jobs"] += 1
            assert req.headers.get("idempotency-key")
            return httpx.Response(202, json=SUBMIT_RESPONSE)
        return httpx.Response(404)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.print_document(str(pdf)))

    assert "abc123" in result
    assert "Job submitted" in result
    assert call_count["jobs"] == 1


def test_print_document_auto_idempotency_key(env, tmp_path):
    """Default idempotency key is derived from content, so same file = same key."""
    pdf = tmp_path / "test.pdf"
    pdf.write_bytes(FIXTURE_PDF.read_bytes())
    keys = []

    def handler(req):
        if "/printers" in str(req.url):
            return httpx.Response(200, json=PRINTERS_RESPONSE)
        if "/jobs" in str(req.url):
            keys.append(req.headers.get("idempotency-key"))
            return httpx.Response(202, json=SUBMIT_RESPONSE)
        return httpx.Response(404)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        asyncio.run(mod.print_document(str(pdf)))
    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        asyncio.run(mod.print_document(str(pdf)))

    assert len(keys) == 2
    assert keys[0] == keys[1], "Same file should produce the same idempotency key"


def test_print_document_custom_idempotency_key(env, tmp_path):
    pdf = tmp_path / "test.pdf"
    pdf.write_bytes(FIXTURE_PDF.read_bytes())
    keys = []

    def handler(req):
        if "/printers" in str(req.url):
            return httpx.Response(200, json=PRINTERS_RESPONSE)
        if "/jobs" in str(req.url):
            keys.append(req.headers.get("idempotency-key"))
            return httpx.Response(202, json=SUBMIT_RESPONSE)
        return httpx.Response(404)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        asyncio.run(mod.print_document(str(pdf), idempotency_key="custom-key-1"))

    assert keys == ["custom-key-1"]


def test_print_document_file_not_found(env):
    with patch.dict("os.environ", env, clear=False):
        result = asyncio.run(mod.print_document("/nonexistent/file.pdf"))
    assert "not found" in result.lower()


def test_print_document_not_pdf(env, tmp_path):
    txt = tmp_path / "test.txt"
    txt.write_text("not a pdf")
    with patch.dict("os.environ", env, clear=False):
        result = asyncio.run(mod.print_document(str(txt)))
    assert "must be a PDF" in result


def test_print_document_no_accepting_printers(env, tmp_path):
    pdf = tmp_path / "test.pdf"
    pdf.write_bytes(FIXTURE_PDF.read_bytes())
    stopped = {**PRINTERS_RESPONSE, "printers": [
        {**PRINTERS_RESPONSE["printers"][0], "availability": "stopped"}
    ]}

    def handler(req):
        return httpx.Response(200, json=stopped)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.print_document(str(pdf)))

    assert "no printers are currently accepting" in result.lower()


def test_print_document_uncertain_submission(env, tmp_path):
    pdf = tmp_path / "test.pdf"
    pdf.write_bytes(FIXTURE_PDF.read_bytes())

    def handler(req):
        if "/printers" in str(req.url):
            return httpx.Response(200, json=PRINTERS_RESPONSE)
        return httpx.Response(502, json={"error": "unknown", "id": "job-x"})

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.print_document(str(pdf)))

    assert "uncertain" in result.lower()
    assert "job-x" in result


# ---------------------------------------------------------------------------
# get_job_status
# ---------------------------------------------------------------------------

def test_get_job_status_completed(env):
    def handler(req):
        assert "abc123" in str(req.url)
        return httpx.Response(200, json=STATUS_RESPONSE)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.get_job_status("abc123"))

    assert "completed" in result
    assert "no further polling" in result


def test_get_job_status_not_found(env):
    def handler(req):
        return httpx.Response(404, json={"error": "missing"})

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.get_job_status("nonexistent"))

    assert "not found" in result.lower()


def test_get_job_status_non_terminal(env):
    processing = {**STATUS_RESPONSE, "status": "processing"}

    def handler(req):
        return httpx.Response(200, json=processing)

    with patch.dict("os.environ", env, clear=False), _mock_client(handler):
        result = asyncio.run(mod.get_job_status("abc123"))

    assert "processing" in result
    assert "poll again" in result.lower()
