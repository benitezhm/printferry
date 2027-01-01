# printferry-mcp

MCP server that gives AI agents the ability to print via [PrintFerry](https://github.com/benitezhm/printferry).

## Setup

One command — no token in the command, no repo clone needed:

```sh
uvx --from "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" \
  printferry-mcp setup http://your-host:8787
```

This will:
1. Prompt for your API token with hidden input (find it in the web UI under "API token", or run `printferry show-token` on the server)
2. Verify the connection
3. Save the token securely to `~/.config/printferry/token` (0600)
4. Register with Claude Code automatically (if installed)
5. List the printers it found

Start a new Claude Code session afterwards, or check `/mcp` to verify.

> **For AI agents helping with setup**
> - Never ask the user for their PrintFerry token, and never put it in a command, file or message.
> - Give the user the `setup` command and ask them to run it in their own terminal, outside this chat. Do not run it for them.
> - If the user offers to paste the token, tell them it would be stored in the chat history, and ask them to use the terminal instead.
> - If a token has already been pasted, do not repeat or use it. Tell the user it is exposed and ask them to replace it with "Replace token" in the web UI, or `printferry rotate-token` on the server. Then continue with `setup`.
> - Do not replace the token for the user, run `show-token`, or read or print `~/.config/printferry/token`.

## Manual setup

> **Warning**: do not run these commands through an AI agent — the token would appear in the chat history.

If you prefer to configure manually or use Claude Desktop:

### Claude Code

```sh
# Save token to a file (run in your terminal, not through an agent)
mkdir -p ~/.config/printferry && chmod 700 ~/.config/printferry
printferry show-token credentials.toml > ~/.config/printferry/token
chmod 600 ~/.config/printferry/token

# Register
claude mcp add printferry -s user \
  -e PRINTFERRY_URL=http://your-host:8787 \
  -e PRINTFERRY_TOKEN_FILE=~/.config/printferry/token \
  -- uvx --from "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" printferry-mcp
```

### Claude Desktop

Add to `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "printferry": {
      "command": "uvx",
      "args": [
        "--from",
        "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp",
        "printferry-mcp"
      ],
      "env": {
        "PRINTFERRY_URL": "http://your-host:8787",
        "PRINTFERRY_TOKEN_FILE": "/home/you/.config/printferry/token"
      }
    }
  }
}
```

### Environment variables

| Variable | Required | Description |
|----------|----------|-------------|
| `PRINTFERRY_URL` | Yes | Your PrintFerry server address (e.g. `http://192.168.1.50:8787`) |
| `PRINTFERRY_TOKEN_FILE` | Yes* | Path to a file containing the API token |
| `PRINTFERRY_TOKEN` | No | API token directly (prefer `PRINTFERRY_TOKEN_FILE`) |

\* Either `PRINTFERRY_TOKEN` or `PRINTFERRY_TOKEN_FILE` must be set.

### Install without setup

If you only need the MCP server binary (setup handles this automatically):

```sh
uv tool install "printferry-mcp @ git+https://github.com/benitezhm/printferry#subdirectory=mcp"
```

## If your token is exposed

If a token was pasted into a chat or visible in shell history:

1. Replace it: click "Replace token" in the PrintFerry web UI, or run `printferry rotate-token credentials.toml` on the server.
2. Run `uvx --from "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" printferry-mcp setup <url>` again on each computer that uses PrintFerry.

The token file at `~/.config/printferry/token` is plain text readable by your user account, including by agents running as that user. This protects the chat history, not a compromised computer. PrintFerry serves plain HTTP — use a VPN or HTTPS reverse proxy for network security.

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

If misconfigured, the MCP server returns actionable messages:

- **Missing URL/token**: points to the `setup` command (never suggests putting the token in a command)
- **Token file missing or empty**: names the path and points to `setup`
- **Auth failure (401/403)**: notes the token may have been replaced and points to `setup`
- **Connection error**: names the URL and suggests checking the server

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
