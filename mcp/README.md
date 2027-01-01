# printferry-mcp

MCP server that gives AI agents the ability to print via [PrintFerry](https://github.com/benitezhm/printferry).

## Install

No need to clone the repository — install directly with `uv` or `pip`:

```sh
# Recommended (uv)
uv tool install "printferry-mcp @ git+https://github.com/benitezhm/printferry#subdirectory=mcp"

# Or with pip
pip install "printferry-mcp @ git+https://github.com/benitezhm/printferry#subdirectory=mcp"
```

To update after a new release:

```sh
uv tool install --reinstall "printferry-mcp @ git+https://github.com/benitezhm/printferry#subdirectory=mcp"
```

## Configuration

Set two environment variables:

| Variable | Required | Description |
|----------|----------|-------------|
| `PRINTFERRY_URL` | Yes | Your PrintFerry server address (e.g. `http://192.168.1.50:8787`) |
| `PRINTFERRY_TOKEN` | Yes* | API token from `printferry show-token` or the web UI |
| `PRINTFERRY_TOKEN_FILE` | No | Path to a file containing the token (alternative to `PRINTFERRY_TOKEN`) |

\* Either `PRINTFERRY_TOKEN` or `PRINTFERRY_TOKEN_FILE` must be set.

### Token file (recommended for Claude Code)

Using `PRINTFERRY_TOKEN_FILE` keeps the token out of your chat transcript:

```sh
# Save your token to a file
printferry show-token credentials.toml > ~/.config/printferry/token

# Or copy it from the web UI
echo "your-token-here" > ~/.config/printferry/token
chmod 600 ~/.config/printferry/token
```

Then point to the file instead of passing the token directly.

## Claude Code

```sh
# Recommended: token file keeps the token out of the transcript
claude mcp add printferry -s user \
  -e PRINTFERRY_URL=http://your-host:8787 \
  -e PRINTFERRY_TOKEN_FILE=~/.config/printferry/token \
  -- printferry-mcp

# Alternative: token directly (visible in transcript)
claude mcp add printferry -s user \
  -e PRINTFERRY_URL=http://your-host:8787 \
  -e PRINTFERRY_TOKEN=your-api-token \
  -- printferry-mcp
```

Start a new Claude Code session after adding the MCP server, or check `/mcp` to verify it connected.

## Claude Desktop

Add to `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "printferry": {
      "command": "printferry-mcp",
      "env": {
        "PRINTFERRY_URL": "http://your-host:8787",
        "PRINTFERRY_TOKEN": "your-api-token"
      }
    }
  }
}
```

Or with a token file:

```json
{
  "mcpServers": {
    "printferry": {
      "command": "printferry-mcp",
      "env": {
        "PRINTFERRY_URL": "http://your-host:8787",
        "PRINTFERRY_TOKEN_FILE": "/home/you/.config/printferry/token"
      }
    }
  }
}
```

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

## Error messages

If misconfigured, the MCP server returns actionable messages explaining what to fix:

- **Missing URL**: tells you to set `PRINTFERRY_URL` and shows the reconfigure command
- **Missing token**: tells you to set `PRINTFERRY_TOKEN` or `PRINTFERRY_TOKEN_FILE`
- **Auth failure (401/403)**: tells you the token was rejected and how to get a new one
- **Connection error**: tells you the server is unreachable and to check the URL

The server never includes the token value in error messages.

## Filesystem access

`print_document` reads the file at `file_path` from the local filesystem of the machine running the MCP server. The agent can only print files it can reference by path. The MCP server does not restrict which paths can be read — access control is the responsibility of the MCP client and the host operating system.

## Example workflow

> "Print the shipping label at ~/Downloads/label.pdf"

1. Agent calls `list_printers` to discover available printers and presets.
2. Agent calls `print_document(file_path="~/Downloads/label.pdf")` — printer and preset are auto-selected.
3. Agent calls `get_job_status(job_id="...")` to confirm the job reached the printer.
4. If status is non-terminal (`queued`, `processing`), agent polls again after 5–10 seconds.
5. `completed` means the print system processed the job — not that paper was physically printed.
