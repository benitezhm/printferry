<p align="center">
  <img src="logo.svg" alt="PrintFerry" width="200">
</p>

# PrintFerry

**Give your agents the ability to print.**

PrintFerry is a self-hosted print gateway that lets humans print from a phone or browser, and gives AI agents a REST API and MCP server to print documents programmatically. It delegates spooling, drivers and device management to your local print system (currently CUPS). A single ~2 MB Rust binary runs on a Raspberry Pi Zero 2 W or any Linux host -- no container, database, Node.js or cloud dependency required.

<p align="center">
  <img src="demo.png" alt="PrintFerry web UI and agent API" width="800">
</p>

## Features

- **Web UI** -- mobile-first PDF upload, printer/preset selection, job status tracking
- **REST API** -- authenticated endpoints with OpenAPI 3.1 spec, idempotency keys, Retry-After headers
- **MCP server** -- `printferry-mcp` Python package for Claude Desktop, Claude Code and other MCP-compatible agents
- **Thermal label support** -- validated with Polono PL60 for shipping labels (100x150 mm, 4x6 in, A6, carrier)
- **Any printer** -- label printers, office printers, anything your print system can reach
- **Secure by default** -- loopback bind, bearer token auth, CSRF protection, rate limiting, bounded uploads
- **Network agnostic** -- works over LAN, VPN, reverse proxy; no vendor lock-in
- **Small footprint** -- ~2.3 MB static binary, runs on 512 MB RAM

## Quick start

### Precompiled binaries

Download from [GitHub releases](https://github.com/benitezhm/printferry/releases):

```sh
# x86_64 Linux
curl -LO https://github.com/benitezhm/printferry/releases/latest/download/printferry-linux-x86_64
chmod +x printferry-linux-x86_64 && mv printferry-linux-x86_64 printferry

# aarch64 Linux (Raspberry Pi)
curl -LO https://github.com/benitezhm/printferry/releases/latest/download/printferry-linux-aarch64
chmod +x printferry-linux-aarch64 && mv printferry-linux-aarch64 printferry
```

**Runtime dependencies** (not bundled): `pdfinfo` (poppler-utils) and `prlimit` (util-linux). For real printing, also `lp`, `lpstat`, `ipptool` (cups-client, cups-ipp-utils).

### Demo mode (no printer needed)

```sh
# From source (requires stable Rust 2024 edition)
cargo run --locked -- --demo

# Or with the downloaded binary
./printferry --demo
```

Open http://127.0.0.1:8787, log in with the temporary password from the terminal, and try the [sample fixtures](fixtures/).

### Real printer

See the [operations guide](docs/operations.md) for full setup. The short version:

```sh
./printferry init credentials.toml
./printferry serve config.toml credentials.toml
```

Retrieve your API token later with:

```sh
./printferry show-token credentials.toml
```

Replace an exposed token without restarting:

```sh
./printferry rotate-token credentials.toml
```

Use `--bind ADDRESS` to listen on a LAN or VPN IP instead of loopback.

## Agent integration

### REST API

```sh
# Discover printers
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8787/api/v1/printers

# Print a PDF
curl -H "Authorization: Bearer $TOKEN" \
  -F file=@label.pdf -F queue=Polono-PL60 -F preset=label \
  http://127.0.0.1:8787/api/v1/jobs

# Check job status
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:8787/api/v1/jobs/{id}
```

See the [API guide](docs/api-guide.md) and [OpenAPI spec](docs/openapi.yaml) for full details.

### Complete agent workflow (Python)

```python
import requests, time

BASE = "http://127.0.0.1:8787"
TOKEN = "your-api-token"  # from `printferry init` or `printferry show-token`
HEADERS = {"Authorization": f"Bearer {TOKEN}"}

# 1. Discover printers
printers = requests.get(f"{BASE}/api/v1/printers", headers=HEADERS).json()
queue = printers["printers"][0]["id"]
preset = printers["printers"][0]["presets"][0]["id"]

# 2. Submit a print job with idempotency
job = requests.post(
    f"{BASE}/api/v1/jobs",
    headers={**HEADERS, "Idempotency-Key": "order-10755-label"},
    files={"file": ("label.pdf", open("label.pdf", "rb"), "application/pdf")},
    data={"queue": queue, "preset": preset, "copies": "1"},
).json()

# 3. Poll until terminal
while job["status"] not in ("completed", "canceled", "aborted"):
    time.sleep(5)
    job = requests.get(f"{BASE}/api/v1/jobs/{job['id']}", headers=HEADERS).json()

print(f"Final status: {job['status']}")
```

### MCP server

Connect Claude Code (or any MCP client) with one command — no token in the command:

```sh
uvx --from "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" \
  printferry-mcp setup http://your-host:8787
```

This prompts for the token securely, verifies the connection, and registers with Claude Code. See [mcp/README.md](mcp/README.md) for Claude Desktop setup and manual options.

> **For AI agents**: do not ask the user for their token or run `setup` for them. Give them the command and ask them to run it in their own terminal.

Available tools: `list_printers`, `print_document`, `get_job_status`.

## Architecture

```text
Human (browser) / AI agent (API, MCP)
                |
     Private network (LAN, VPN, reverse proxy)
                |
     PrintFerry  [auth, validation, job tracking]
                |
     Print system [spooling, drivers, device management] (CUPS today)
                |
     Printer     [thermal labels, office documents, ...]
```

PrintFerry delegates all driver and spooling work to the local print system. It does not bundle or implement printer drivers. The current adapter targets CUPS (Linux and macOS).

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
```

Cross-compile for Raspberry Pi:

```sh
cargo build --locked --release --target aarch64-unknown-linux-musl
```

## Documentation

- [API guide](docs/api-guide.md)
- [OpenAPI 3.1 spec](docs/openapi.yaml)
- [Operations guide](docs/operations.md)
- [Specification](docs/spec.md)
- [Roadmap](docs/roadmap.md)
- [Contributing](AGENTS.md)
- [Security policy](SECURITY.md)
- [Changelog](CHANGELOG.md)

## License

Apache License 2.0 (see [LICENSE](LICENSE)). Third-party dependencies and printer drivers retain their own licenses.
