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

### Demo mode (no printer needed)

```sh
# Requires Linux, stable Rust 2024 edition, poppler-utils, util-linux
cargo run --locked -- --demo
```

Open http://127.0.0.1:8787, log in with the temporary password from the terminal, and try the [sample fixtures](fixtures/).

### Real printer

See the [operations guide](docs/operations.md) for full setup. The short version:

```sh
cargo build --locked --release
./target/release/printferry init credentials.toml
./target/release/printferry serve config.toml credentials.toml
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

### MCP server

Install the MCP server for Claude Desktop or Claude Code:

```sh
cd mcp && pip install .
```

Configure your MCP client with `PRINTFERRY_URL` and `PRINTFERRY_TOKEN` environment variables. See [mcp/README.md](mcp/README.md) for setup examples.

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
