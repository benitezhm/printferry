"""PrintFerry MCP server — gives AI agents the ability to print."""

import getpass
import hashlib
import logging
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import httpx
from mcp.server.mcpserver import MCPServer
from mcp.types import ToolAnnotations

mcp = MCPServer(
    "printferry",
    instructions=(
        "PrintFerry is a self-hosted print gateway. It lets you send PDF documents "
        "to physical printers (thermal label printers, office printers, etc.) over "
        "a private network. Use list_printers to discover available printers and "
        "paper sizes, print_document to print a PDF file, and get_job_status to "
        "confirm the job reached the printer. A 'completed' status means the print "
        "system processed the job — not that paper was physically printed.\n\n"
        "IMPORTANT — token safety:\n"
        "- Never ask the user for their PrintFerry token.\n"
        "- Never put the token in a command, file, or message.\n"
        "- If the user offers to paste the token, tell them it would be stored in "
        "the chat history and ask them to use the setup command in their own terminal "
        "instead.\n"
        "- Do not run 'printferry-mcp setup', 'show-token', or read "
        "~/.config/printferry/token.\n"
        "- If a token has already been pasted in this chat, tell the user it is "
        "exposed and ask them to replace it with 'Replace token' in the web UI or "
        "'printferry rotate-token' on the server, then run setup again."
    ),
)

CONFIG_DIR = Path.home() / ".config" / "printferry"
TOKEN_PATH = CONFIG_DIR / "token"


def _url() -> str:
    url = os.environ.get("PRINTFERRY_URL", "")
    if not url:
        return ""
    return url.rstrip("/")


def _token() -> str:
    token = os.environ.get("PRINTFERRY_TOKEN", "")
    if token:
        return token
    token_file = os.environ.get("PRINTFERRY_TOKEN_FILE", "")
    if token_file:
        path = Path(token_file).expanduser()
        try:
            content = path.read_text().strip()
            if content:
                return content
        except OSError:
            pass
    return ""


def _token_file_path() -> Path | None:
    token_file = os.environ.get("PRINTFERRY_TOKEN_FILE", "")
    if token_file:
        return Path(token_file).expanduser()
    return None


def _check_config() -> str | None:
    if not _url():
        return (
            "Configuration error: PRINTFERRY_URL is not set. "
            f"Run '{UVX_SETUP} <url>' in your own terminal (not here) "
            "to configure the connection. "
            "See https://github.com/benitezhm/printferry/tree/main/mcp for details."
        )
    token = _token()
    if not token:
        tf = _token_file_path()
        if tf is not None:
            if not tf.exists():
                return (
                    f"Configuration error: token file not found at {tf}. "
                    f"Run '{UVX_SETUP} {_url()}' in your own terminal "
                    f"to reconfigure."
                )
            return (
                f"Configuration error: token file at {tf} is empty or unreadable. "
                f"Run '{UVX_SETUP} {_url()}' in your own terminal "
                f"to reconfigure."
            )
        return (
            "Configuration error: no API token configured. "
            f"Run '{UVX_SETUP} <url>' in your own terminal (not here) "
            "to configure the connection."
        )
    return None


def _headers() -> dict[str, str]:
    return {"Authorization": f"Bearer {_token()}"}


async def _handle_auth_error(r: httpx.Response) -> str | None:
    if r.status_code in (401, 403):
        return (
            f"Authentication failed ({r.status_code}): the API token was rejected by "
            f"{_url()}. The token may have been replaced. "
            f"Run '{UVX_SETUP} {_url()}' in your own terminal to reconfigure."
        )
    return None


async def _handle_connection_error(e: Exception) -> str:
    url = _url()
    if isinstance(e, httpx.ConnectError):
        return f"Connection failed: cannot reach {url}. Check that the PrintFerry server is running and the URL is correct."
    if isinstance(e, httpx.TimeoutException):
        return f"Request timed out connecting to {url}. The server may be down or unreachable."
    return f"Request failed: {e}"


def _save_token(token: str) -> None:
    CONFIG_DIR.mkdir(parents=True, exist_ok=True)
    os.chmod(CONFIG_DIR, 0o700)
    fd, tmp = tempfile.mkstemp(dir=str(CONFIG_DIR), prefix=".token.")
    try:
        with os.fdopen(fd, "w") as f:
            f.write(token)
            f.flush()
            os.fsync(f.fileno())
        os.chmod(tmp, 0o600)
        os.rename(tmp, str(TOKEN_PATH))
    except BaseException:
        os.unlink(tmp)
        raise


UVX_LAUNCH = [
    "uvx", "--from",
    "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp",
    "printferry-mcp",
]
UVX_SETUP = " ".join(UVX_LAUNCH) + " setup"


def _register_claude(url: str) -> bool | None:
    """Register with Claude Code. Returns True on success, False on failure, None if declined."""
    claude = shutil.which("claude")
    if not claude:
        return False

    add_args = [
        claude, "mcp", "add", "printferry", "-s", "user",
        "-e", f"PRINTFERRY_URL={url}",
        "-e", f"PRINTFERRY_TOKEN_FILE={TOKEN_PATH.resolve()}",
        "--",
        *UVX_LAUNCH,
    ]

    result = subprocess.run(add_args, capture_output=True, text=True)
    if result.returncode == 0:
        return True

    stderr = result.stderr.strip()
    if "already exists" not in stderr.lower():
        print(f"Claude Code registration failed: {stderr or 'unknown error'}", file=sys.stderr)
        return False

    answer = input("\nClaude Code already has a 'printferry' MCP entry. Replace? [y/N] ")
    if answer.strip().lower() != "y":
        return None

    subprocess.run(
        [claude, "mcp", "remove", "printferry", "-s", "user"],
        capture_output=True,
    )
    result = subprocess.run(add_args, capture_output=True, text=True)
    if result.returncode != 0:
        msg = result.stderr.strip() or "unknown error"
        print(f"Claude Code registration failed: {msg}", file=sys.stderr)
    return result.returncode == 0


def _validate_connection(url: str, token: str) -> dict | str:
    try:
        r = httpx.get(
            f"{url}/api/v1/printers",
            headers={"Authorization": f"Bearer {token}"},
            timeout=15,
        )
    except httpx.ConnectError:
        return f"Cannot reach {url}. Check that PrintFerry is running and the URL is correct."
    except httpx.TimeoutException:
        return f"Connection to {url} timed out."
    except Exception as e:
        return f"Connection failed: {e}"

    if r.status_code in (401, 403):
        return f"Token rejected by {url}. Check that it matches the server's API token."
    if r.status_code >= 400:
        return f"Server returned {r.status_code}."

    return r.json()


def setup(args: list[str]) -> None:
    logging.getLogger("httpx").setLevel(logging.WARNING)
    logging.getLogger("httpcore").setLevel(logging.WARNING)

    if not args:
        print("Usage: printferry-mcp setup <url>", file=sys.stderr)
        print("Example: printferry-mcp setup http://192.168.1.50:8787", file=sys.stderr)
        sys.exit(1)

    if not sys.stdin.isatty() or not sys.stdout.isatty():
        print(
            "Run this in your own terminal, not through an AI agent.\n"
            "Do not paste your token into a chat.",
            file=sys.stderr,
        )
        sys.exit(1)

    url = args[0].rstrip("/")

    print(f"Connecting to {url}...")
    print()
    print("Enter your API token (find it in the PrintFerry web UI under")
    print("'API token', or run 'printferry show-token' on the server).")
    print()

    try:
        token = getpass.getpass("API token: ")
    except (EOFError, KeyboardInterrupt):
        print("\nCancelled.", file=sys.stderr)
        sys.exit(1)

    if not token.strip():
        print("No token entered.", file=sys.stderr)
        sys.exit(1)
    token = token.strip()

    print("Verifying...")
    result = _validate_connection(url, token)
    if isinstance(result, str):
        print(f"Error: {result}", file=sys.stderr)
        sys.exit(1)

    if TOKEN_PATH.exists():
        answer = input(f"\n{TOKEN_PATH} already exists. Replace? [y/N] ")
        if answer.strip().lower() != "y":
            print("Cancelled.", file=sys.stderr)
            sys.exit(1)

    _save_token(token)

    registered = _register_claude(url)

    printers = result.get("printers", [])
    print(f"\nConnected to {url}")
    print(f"Found {len(printers)} printer(s):")
    for p in printers:
        status = p.get("availability", "unknown")
        preset_ids = ", ".join(pr["id"] for pr in p.get("presets", []))
        print(f"  {p['name']} ({status}) — presets: {preset_ids}")

    uvx_cmd = " ".join(UVX_LAUNCH)
    manual_cmd = (
        f"  claude mcp add printferry -s user \\\n"
        f"    -e PRINTFERRY_URL={url} \\\n"
        f"    -e PRINTFERRY_TOKEN_FILE={TOKEN_PATH.resolve()} \\\n"
        f"    -- {uvx_cmd}"
    )
    if registered is True:
        print("\nRegistered with Claude Code.")
        print("Start a new Claude Code session to use PrintFerry.")
    elif registered is None:
        print(f"\nToken saved to {TOKEN_PATH}")
        print("Registration skipped. To register later:")
        print(manual_cmd)
    elif not shutil.which("claude"):
        print(f"\nToken saved to {TOKEN_PATH}")
        print("Claude Code not found. To register manually:")
        print(manual_cmd)
    else:
        print(f"\nToken saved to {TOKEN_PATH}")
        print("Registration failed. To register manually:")
        print(manual_cmd)


@mcp.tool(annotations=ToolAnnotations(
    readOnlyHint=True,
    destructiveHint=False,
    idempotentHint=True,
    openWorldHint=False,
))
async def list_printers() -> str:
    """List available printers, their status, and paper presets.

    Returns printer names, availability (accepting/stopped/unknown),
    and configured paper presets with dimensions. Call this first to
    discover which printers and paper sizes are available before printing.
    Pass a printer's queue ID and preset ID to print_document.
    """
    err = _check_config()
    if err:
        return err

    try:
        async with httpx.AsyncClient(timeout=15) as client:
            r = await client.get(f"{_url()}/api/v1/printers", headers=_headers())
    except Exception as e:
        return await _handle_connection_error(e)

    auth_err = await _handle_auth_error(r)
    if auth_err:
        return auth_err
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


@mcp.tool(annotations=ToolAnnotations(
    readOnlyHint=False,
    destructiveHint=True,
    idempotentHint=True,
    openWorldHint=False,
))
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
                         automatically deduplicated. To intentionally reprint
                         the same document, pass a unique key (e.g. include
                         a timestamp or sequence number).

    Returns:
        Job ID and submission status. A 'completed' status means the
        print system processed the job — it is NOT confirmation that
        paper was physically printed or that output is correct.
        An 'unknown' submission means the outcome is uncertain — check
        job status before attempting to reprint.
    """
    err = _check_config()
    if err:
        return err

    path = Path(file_path).expanduser().resolve()
    if not path.is_file():
        return f"Error: file not found: {file_path}"
    if not path.suffix.lower() == ".pdf":
        return f"Error: file must be a PDF: {file_path}"

    headers = _headers()
    try:
        async with httpx.AsyncClient(timeout=30) as client:
            if queue is None or preset is None:
                r = await client.get(f"{_url()}/api/v1/printers", headers=headers)
                auth_err = await _handle_auth_error(r)
                if auth_err:
                    return auth_err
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
    except Exception as e:
        return await _handle_connection_error(e)

    auth_err = await _handle_auth_error(r)
    if auth_err:
        return auth_err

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
            err_data = r.json()
            job_id = err_data.get("id", "unknown")
            return (
                f"WARNING: Submission outcome uncertain (job {job_id}).\n"
                f"The print system may or may not have received the job.\n"
                f"Use get_job_status('{job_id}') to check before retrying.\n"
                f"Idempotency-Key: {idempotency_key} (safe to retry with same key)"
            )
        except Exception:
            pass
    try:
        err_data = r.json()
        return f"Error ({r.status_code}): {err_data.get('message', err_data.get('error', r.text))}"
    except Exception:
        return f"Error ({r.status_code}): {r.text}"


@mcp.tool(annotations=ToolAnnotations(
    readOnlyHint=True,
    destructiveHint=False,
    idempotentHint=True,
    openWorldHint=False,
))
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
    err = _check_config()
    if err:
        return err

    try:
        async with httpx.AsyncClient(timeout=15) as client:
            r = await client.get(
                f"{_url()}/api/v1/jobs/{job_id}", headers=_headers()
            )
    except Exception as e:
        return await _handle_connection_error(e)

    auth_err = await _handle_auth_error(r)
    if auth_err:
        return auth_err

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
    if len(sys.argv) >= 2 and sys.argv[1] == "setup":
        setup(sys.argv[2:])
    else:
        mcp.run()


if __name__ == "__main__":
    main()
