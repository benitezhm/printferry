# printferry-mcp

MCP server that gives AI agents the ability to print via [PrintFerry](https://github.com/benitezhm/printferry).

## Install

```sh
cd mcp/
pip install .
# or
uv pip install .
```

## Configuration

Set two environment variables:

```sh
export PRINTFERRY_URL="http://your-printferry-host:8787"   # your PrintFerry instance
export PRINTFERRY_TOKEN="your-api-token-here"        # from `printferry init`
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
claude mcp add printferry -- printferry-mcp \
  --env PRINTFERRY_URL=http://your-printferry-host:8787 \
  --env PRINTFERRY_TOKEN=your-api-token-here
```

## Tools

| Tool | Description |
|------|-------------|
| `list_printers` | Discover available printers, paper presets, and status |
| `print_document` | Print a PDF file (auto-selects printer/preset if not specified) |
| `get_job_status` | Check whether a print job completed |

## Example

> "Print the shipping label at ~/Downloads/label.pdf"

The agent calls `list_printers` to find available printers, then `print_document` with the file path, and optionally `get_job_status` to confirm.
