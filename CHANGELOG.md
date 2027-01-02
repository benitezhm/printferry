# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.9] - 2027-01-02

### Added

- Clear jobs: `DELETE /api/v1/jobs` endpoint and "Clear" button in the web UI to reset the job list without restarting the service.

### Fixed

- CSRF enforcement now covers DELETE requests in addition to POST.

## [0.1.8] - 2027-01-02

### Changed

- Web UI: API token is masked by default (`d02 ******** fd9`). Eye toggle to reveal; copy always copies the full value.

## [0.1.7] - 2027-01-01

### Added

- MCP: `printferry-mcp setup <url>` — one-command setup that prompts for the token securely, verifies the connection, saves the token file, and registers with Claude Code. Refuses to run outside an interactive terminal.
- MCP: `PRINTFERRY_TOKEN_FILE` support — read token from a file instead of passing it directly, keeping it out of chat transcripts.
- MCP: agent safety instructions — MCP server instructs agents never to ask for or handle the token, and error messages point to `setup` instead of suggesting commands with tokens.
- MCP: actionable error messages for missing config, auth failures, and connection errors (token file missing/empty names the path, auth failure notes the token may have been replaced).
- MCP: auto-select first accepting printer and preset when not specified.
- MCP: automatic idempotency key derived from file content when not provided.
- `rotate-token` CLI command — replace an exposed API token without restarting the server.
- Web UI "Replace token" button next to the API token.
- Web UI "Connect an agent" box with pre-filled setup command (no token in the command).
- Running server detects credential file changes within 5 seconds — no restart needed after `rotate-token`.
- CI: MCP Python tests (`mcp/test_setup.py`) run in the GitHub Actions workflow.

### Changed

- Credentials stored in `/var/lib/printferry/` (systemd `StateDirectory`) instead of `/etc/printferry/` for token rotation support. Config remains read-only in `/etc`.
- Token is now runtime-replaceable via `RwLock` instead of immutable `Arc`.
- MCP: `_register_claude` always registers the full `uvx --from ...` command instead of a local binary path that may not persist after `uvx` exits.
- MCP: `_register_claude` tries `add` first, detects existing entries, and asks before replacing — no more silent overwrites.
- MCP: `_save_token` writes via a temporary file and atomic rename, ensuring 0600 permissions even when replacing an existing file.
- MCP: `httpx` INFO log lines suppressed during `setup`.
- All user-facing messages (error messages, web UI, CLI, README) use the full `uvx --from ...` command form.
- Token rotation errors check `io::ErrorKind` (`PermissionDenied`, `ReadOnlyFilesystem`) instead of matching error message text, with a migration hint for systemd `ProtectSystem=strict`.
- Migration steps in `docs/operations.md` now include installing the new service file, `systemctl daemon-reload`, and restart.

## [0.1.6] - 2027-01-01

### Added

- Web UI shows API token behind operator login — click "API token" to reveal and copy.
- `show-token` CLI command and plaintext token storage (from v0.1.2) are now complemented by browser access.

## [0.1.5] - 2027-01-01

### Fixed

- Use CUPS Unix socket instead of TCP for printer commands — fixes persistent "unknown" printer status on systems where CUPS does not listen on TCP port 631.
- Printer availability now cached (15s fresh, 2min stale fallback) — transient failures no longer cause "unknown" status.

## [0.1.3] - 2027-01-01

### Fixed

- Bearer token auth now works with both old (SHA-256 hashed) and new (plaintext) credential files.

## [0.1.2] - 2027-01-01

### Added

- `show-token` CLI command to retrieve the API token from a credentials file.
- API token now stored in plaintext (256-bit random) for easy retrieval. Backward compatible with existing SHA-256 hashed tokens.

### Changed

- Documentation updated across README, operations guide, API guide and MCP README to reference `show-token`.

## [0.1.1] - 2027-01-01

### Changed

- Web UI job list now polls every second for live updates (agent-submitted jobs appear immediately).
- MCP `print_document` generates content-derived idempotency keys by default for safe retries.
- MCP `print_document` refuses to auto-select a printer that is not accepting jobs.
- MCP `get_job_status` reports terminal vs non-terminal state with polling guidance.
- MCP `print_document` handles 502 uncertain outcomes with explicit guidance.
- Corrected binary download URLs in README to match release asset filenames.
- Corrected Claude Code MCP installation command (`-e` flags before `--` separator).
- Softened CUPS-specific language across OpenAPI spec, error messages and UI to be print-system-agnostic.
- SECURITY.md restructured with version table and private vulnerability reporting link.
- Documentation consistency pass: updated test counts, platform claims and API examples.

## [0.1.0] - 2026-12-30

### Added

- Mobile-first web UI for PDF upload, printer/preset selection, copy count and job status.
- REST API (`/api/v1/`) with bearer token authentication, idempotency keys and Retry-After headers.
- MCP server (`printferry-mcp`) with `list_printers`, `print_document` and `get_job_status` tools.
- OpenAPI 3.1 specification and API integration guide.
- CUPS adapter with validated queue/preset submission, bounded subprocesses and timeout handling.
- Demo mode (`--demo`) with synthetic queues for testing without a printer.
- `--bind ADDRESS` flag for listening on a LAN or VPN address instead of loopback.
- Paper dimension reporting (`width_mm`, `height_mm`) on the printers endpoint.
- PDF page-size detection with automatic preset matching and multi-label batch support.
- Thermal label presets: 100x150 mm, 4x6 in, A6, 102.3x152 mm carrier labels.
- Cross-compilation support for `aarch64-unknown-linux-musl` (Raspberry Pi).
- systemd service example, operations guide and deployment documentation.

### Security

- Loopback-only bind by default; explicit `--bind` required for network access.
- Argon2id password hashing for operator login.
- Bearer token authentication for all API routes.
- CSRF protection with per-session tokens and Origin checks.
- Rate limiting: 8 login attempts, 30 submissions, 240 authenticated ops per minute.
- Bounded uploads (configurable max file size, page count and copy count).
- No shell interpolation, no arbitrary CUPS options, no default credentials.
- Refuses to run as root.

[0.1.8]: https://github.com/benitezhm/printferry/releases/tag/v0.1.8
[0.1.7]: https://github.com/benitezhm/printferry/releases/tag/v0.1.7
[0.1.6]: https://github.com/benitezhm/printferry/releases/tag/v0.1.6
[0.1.5]: https://github.com/benitezhm/printferry/releases/tag/v0.1.5
[0.1.4]: https://github.com/benitezhm/printferry/releases/tag/v0.1.4
[0.1.3]: https://github.com/benitezhm/printferry/releases/tag/v0.1.3
[0.1.2]: https://github.com/benitezhm/printferry/releases/tag/v0.1.2
[0.1.1]: https://github.com/benitezhm/printferry/releases/tag/v0.1.1
[0.1.0]: https://github.com/benitezhm/printferry/releases/tag/v0.1.0
