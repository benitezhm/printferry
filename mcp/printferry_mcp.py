"""PrintFerry MCP server — gives AI agents the ability to print."""

import json
import os
from pathlib import Path

import httpx
from mcp.server.mcpserver import MCPServer

mcp = MCPServer("printferry")


def _url() -> str:
    url = os.environ.get("PRINTFERRY_URL", "")
    if not url:
        raise RuntimeError("PRINTFERRY_URL environment variable is required")
    return url.rstrip("/")


def _token() -> str:
    token = os.environ.get("PRINTFERRY_TOKEN", "")
    if not token:
        raise RuntimeError("PRINTFERRY_TOKEN environment variable is required")
    return token


def _headers() -> dict[str, str]:
    return {"Authorization": f"Bearer {_token()}"}


@mcp.tool()
async def list_printers() -> str:
    """List available printers, their status, and paper presets.

    Returns printer names, availability (accepting/stopped/unknown),
    and configured paper presets with dimensions. Use this to discover
    which printers and paper sizes are available before printing.
    """
    async with httpx.AsyncClient(timeout=15) as client:
        r = await client.get(f"{_url()}/api/v1/printers", headers=_headers())
        r.raise_for_status()
        data = r.json()

    lines = []
    for printer in data.get("printers", []):
        lines.append(f"Printer: {printer['name']} (id: {printer['id']})")
        lines.append(f"  Status: {printer.get('availability', 'unknown')}")
        for preset in printer.get("presets", []):
            dim = ""
            if "width_mm" in preset and "height_mm" in preset:
                dim = f" ({preset['width_mm']}x{preset['height_mm']} mm)"
            lines.append(f"  Preset: {preset['id']} — {preset['paper']}{dim}")
    lines.append(f"Limits: max {data.get('max_pages', '?')} pages, "
                 f"{data.get('max_mib', '?')} MiB, "
                 f"{data.get('max_copies', '?')} copies")
    return "\n".join(lines)


@mcp.tool()
async def print_document(
    file_path: str,
    queue: str | None = None,
    preset: str | None = None,
    copies: int = 1,
) -> str:
    """Print a PDF document on a PrintFerry-connected printer.

    Args:
        file_path: Absolute path to a PDF file on the local filesystem.
        queue: Printer queue ID (from list_printers). If omitted, uses
               the first printer that is accepting jobs.
        preset: Paper preset ID (from list_printers). If omitted, uses
                the first preset on the selected printer.
        copies: Number of copies to print (default 1).

    Returns:
        Job ID and submission status. A 'completed' status means the
        CUPS print scheduler processed the job — it is NOT confirmation
        that paper was physically printed or that output is correct.
    """
    path = Path(file_path).expanduser().resolve()
    if not path.is_file():
        return f"Error: file not found: {file_path}"
    if not path.suffix.lower() == ".pdf":
        return f"Error: file must be a PDF: {file_path}"

    headers = _headers()
    async with httpx.AsyncClient(timeout=30) as client:
        if queue is None or preset is None:
            r = await client.get(f"{_url()}/api/v1/printers", headers=headers)
            r.raise_for_status()
            printers = r.json().get("printers", [])
            if not printers:
                return "Error: no printers configured"
            if queue is None:
                accepting = [p for p in printers if p.get("availability") == "accepting"]
                selected = accepting[0] if accepting else printers[0]
                queue = selected["id"]
            else:
                selected = next((p for p in printers if p["id"] == queue), None)
                if selected is None:
                    return f"Error: printer '{queue}' not found"
            if preset is None:
                presets = selected.get("presets", [])
                if not presets:
                    return f"Error: no presets on printer '{queue}'"
                preset = presets[0]["id"]

        pdf_bytes = path.read_bytes()
        r = await client.post(
            f"{_url()}/api/v1/jobs",
            headers=headers,
            files={"file": (path.name, pdf_bytes, "application/pdf")},
            data={"queue": queue, "preset": preset, "copies": str(copies)},
        )

    if r.status_code == 202:
        job = r.json()
        return (
            f"Job submitted: {job.get('id', '?')}\n"
            f"Queue: {job.get('queue')}, Preset: {job.get('preset')}\n"
            f"Pages: {job.get('pages')}, Copies: {job.get('copies')}\n"
            f"Submission: {job.get('submission')}\n"
            f"Status: {job.get('status')}\n"
            f"Use get_job_status('{job.get('id', '')}') to check progress."
        )
    try:
        err = r.json()
        return f"Error ({r.status_code}): {err.get('message', err.get('error', r.text))}"
    except Exception:
        return f"Error ({r.status_code}): {r.text}"


@mcp.tool()
async def get_job_status(job_id: str) -> str:
    """Check the status of a print job.

    Args:
        job_id: The job ID returned by print_document.

    Returns:
        Current job status. Possible values:
        - queued: waiting in the print queue
        - processing: currently being printed
        - completed: CUPS finished processing (not proof of physical print)
        - canceled / aborted / stopped: job did not complete
        - unknown: status could not be determined
    """
    async with httpx.AsyncClient(timeout=15) as client:
        r = await client.get(
            f"{_url()}/api/v1/jobs/{job_id}", headers=_headers()
        )

    if r.status_code == 404:
        return f"Job '{job_id}' not found."

    r.raise_for_status()
    job = r.json()
    return (
        f"Job: {job.get('id')}\n"
        f"Queue: {job.get('queue')}, Preset: {job.get('preset')}\n"
        f"Pages: {job.get('pages')}, Copies: {job.get('copies')}\n"
        f"Submission: {job.get('submission')}\n"
        f"Status: {job.get('status')}"
    )


def main():
    mcp.run()


if __name__ == "__main__":
    main()
