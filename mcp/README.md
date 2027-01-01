# printferry-mcp

MCP server that gives AI agents the ability to print via [PrintFerry](https://github.com/benitezhm/printferry).

## Install

```sh
# From the repository
cd mcp/
pip install .

# Or with uv (recommended)
uv tool install ./mcp
```

After editing the MCP code, reinstall with `uv tool install --reinstall ./mcp` or `pip install ./mcp`.

## Configuration

Set two environment variables:

```sh
export PRINTFERRY_URL="http://your-printferry-host:8787"   # your PrintFerry instance
export PRINTFERRY_TOKEN="your-api-token-here"        # from `printferry init` or `printferry show-token`
```

## Claude Desktop

Add to `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "printferry": {
      "command": "printferry-mcp",
      "env": {
        "PRINTFERRY_URL": "http://your-printferry-host:8787",
        "PRINTFERRY_TOKEN": "your-api-token-here"
      }
    }
  }
}
```

## Claude Code

```sh
# Available in the current project only (default)
claude mcp add printferry \
  -e PRINTFERRY_URL=http://your-printferry-host:8787 \
  -e PRINTFERRY_TOKEN=your-api-token-here \
  -- printferry-mcp

# Available in all projects
claude mcp add printferry -s user \
  -e PRINTFERRY_URL=http://your-printferry-host:8787 \
  -e PRINTFERRY_TOKEN=your-api-token-here \
  -- printferry-mcp
```

Start a new Claude Code session after adding the MCP server, or check `/mcp` to verify it connected.

## Tools

| Tool | Description |
|------|-------------|
| `list_printers` | Discover available printers, paper presets, and status |
| `print_document` | Print a PDF file (auto-selects printer/preset if not specified) |
| `get_job_status` | Check whether a print job completed |

### print_document parameters

| Parameter | Required | Description |
|-----------|----------|-------------|
| `file_path` | Yes | Absolute path to a PDF file on the local filesystem |
| `queue` | No | Printer queue ID (from `list_printers`). Defaults to first accepting printer |
| `preset` | No | Paper preset ID. Defaults to first preset on selected printer |
| `copies` | No | Number of copies (default 1) |
| `idempotency_key` | No | Key for safe retries. Same key + same payload = same result. If omitted, derived from file content + options (identical calls auto-deduplicate) |

## Filesystem access

`print_document` reads the file at `file_path` from the local filesystem of the machine running the MCP server. The agent can only print files it can reference by path. The MCP server does not restrict which paths can be read — access control is the responsibility of the MCP client and the host operating system.

## Example workflow

> "Print the shipping label at ~/Downloads/label.pdf"

1. Agent calls `list_printers` to discover available printers and presets.
2. Agent calls `print_document(file_path="~/Downloads/label.pdf")` — printer and preset are auto-selected.
3. Agent calls `get_job_status(job_id="...")` to confirm the job reached the printer.
4. If status is non-terminal (`queued`, `processing`), agent polls again after 5–10 seconds.
5. `completed` means the print system processed the job — not that paper was physically printed.
