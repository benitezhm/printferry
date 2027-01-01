"""PrintFerry MCP server — gives AI agents the ability to print."""

import hashlib
import os
from pathlib import Path

import httpx
from mcp.server.mcpserver import MCPServer

mcp = MCPServer(
    "printferry",
    instructions=(
        "PrintFerry is a self-hosted print gateway. It lets you send PDF documents "
        "to physical printers (thermal label printers, office printers, etc.) over "
        "a private network. Use list_printers to discover available printers and "
        "paper sizes, print_document to print a PDF file, and get_job_status to "
        "confirm the job reached the printer. A 'completed' status means the print "
        "system processed the job — not that paper was physically printed."
    ),
)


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
    and configured paper presets with dimensions. Call this first to
    discover which printers and paper sizes are available before printing.
    Pass a printer's queue ID and preset ID to print_document.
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
    idempotency_key: str | None = None,
) -> str:
    """Print a PDF document on a PrintFerry-connected printer.

    Args:
        file_path: Absolute path to a PDF file on the local filesystem.
        queue: Printer queue ID (from list_printers). If omitted, uses
               the first printer that is accepting jobs.
        preset: Paper preset ID (from list_printers). If omitted, uses
                the first preset on the selected printer.
        copies: Number of copies to print (default 1).
        idempotency_key: Optional key for safe retries. If the same key
                         and payload are sent again, the original receipt
                         is returned instead of printing a second time.
                         If omitted, a key is derived from the file content,
                         queue, preset, and copies — so identical calls are
                         automatically deduplicated.

    Returns:
        Job ID and submission status. A 'completed' status means the
        print system processed the job — it is NOT confirmation that
        paper was physically printed or that output is correct.
        An 'unknown' submission means the outcome is uncertain — check
        job status before attempting to reprint.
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
                if accepting:
                    selected = accepting[0]
                else:
                    return (
                        f"Error: no printers are currently accepting jobs. "
                        f"Available printers: {', '.join(p['id'] + ' (' + p.get('availability', 'unknown') + ')' for p in printers)}"
                    )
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
        if idempotency_key is None:
            h = hashlib.sha256()
            h.update(f"{queue}/{preset}/{copies}/".encode())
            h.update(pdf_bytes)
            idempotency_key = h.hexdigest()[:32]
        headers["Idempotency-Key"] = idempotency_key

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
            f"Idempotency-Key: {idempotency_key}\n"
            f"Use get_job_status('{job.get('id', '')}') to check progress."
        )
    if r.status_code == 502:
        try:
            err = r.json()
            job_id = err.get("id", "unknown")
            return (
                f"WARNING: Submission outcome uncertain (job {job_id}).\n"
                f"The print system may or may not have received the job.\n"
                f"Use get_job_status('{job_id}') to check before retrying.\n"
                f"Idempotency-Key: {idempotency_key} (safe to retry with same key)"
            )
        except Exception:
            pass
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
        - processing: currently being sent to the printer
        - completed: print system finished processing (NOT proof of physical
          print — the document was handed to the printer, not confirmed printed)
        - canceled / aborted / stopped: job did not complete (terminal)
        - unknown: status could not be determined

        Terminal states (completed, canceled, aborted): no further polling needed.
        Non-terminal states (queued, processing, held, unknown): poll again after
        5-10 seconds.
    """
    async with httpx.AsyncClient(timeout=15) as client:
        r = await client.get(
            f"{_url()}/api/v1/jobs/{job_id}", headers=_headers()
        )

    if r.status_code == 404:
        return f"Job '{job_id}' not found. It may have expired (24h) or the service restarted."

    r.raise_for_status()
    job = r.json()
    status = job.get("status", "unknown")
    terminal = status in ("completed", "canceled", "aborted")
    return (
        f"Job: {job.get('id')}\n"
        f"Queue: {job.get('queue')}, Preset: {job.get('preset')}\n"
        f"Pages: {job.get('pages')}, Copies: {job.get('copies')}\n"
        f"Submission: {job.get('submission')}\n"
        f"Status: {status}\n"
        f"{'Terminal state — no further polling needed.' if terminal else 'Non-terminal — poll again in 5-10 seconds.'}"
    )


def main():
    mcp.run()


if __name__ == "__main__":
    main()
