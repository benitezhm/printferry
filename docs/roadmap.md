# Implementation roadmap

Work in small, testable milestones. Commit each independently, with clear acceptance criteria. Scope is deliberately label-first.

## M0 — Repository and hardware validation

- [ ] Create personal GitHub repository `printferry`; confirm visibility and license.
- [x] Record printer model and USB IDs; create and test a CUPS queue on the Pi.
- [x] Determine actual media presets and verify generic shipping-label PDF scale and barcode.
- [ ] Test remote browser over cellular with VPN connected; restrict peer-to-peer access rules.
- [ ] Preserve deployment configuration locally; never commit secrets.

## M1 — Minimal Rust application

- [x] Initialize Cargo project; define config, domain structs, print adapter trait and fake adapter.
- [x] Implement local CUPS submission with validated queues/presets, bounded safe subprocess handling and timeout semantics.
- [x] Implement queue discovery/status and job lookup; verify on CUPS and simulate failures in unit tests.
- [x] Implement PDF limits and temporary-file handling.
- [x] Implement local development server and non-production smoke-test upload path; no unauthenticated network release.
- [x] Test on Fedora x86_64 and cross-build aarch64 Linux musl.
- [ ] Execute on aarch64 Linux and measure on the target Pi.

## M2 — Usable private MVP

- [x] Operator auth, rate limiting, session expiry, CSRF and private deployment settings.
- [x] Mobile-friendly UI, accessibility labels, upload, print preset, copy count and status view.
- [x] Detect PDF size and page count before printing, select a unique preset and test queue changes in Chromium.
- [x] Versioned API token authentication, idempotency and job routes.
- [x] Tests: valid print, malformed/oversize PDF, invalid queue/preset, duplicate concurrent request, unknown submission outcome, auth and cross-origin cases.
- [x] Validate actual label dimensions and barcode readability on hardware.
- [x] Include synthetic label, two-page carrier, five-page A6, 4 × 6 in and A4 fixtures in the repository.

## M3 — Packaging and pilot

- [x] Add systemd example with non-root service account, restart and reviewed hardening options.
- [x] Verify Linux release builds and local credential persistence and session invalidation on process restart.
- [x] Run the prepared CI workflow on GitHub: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, Python MCP tests, dependency audit/license review, Linux build for x86_64 and aarch64.
- [x] Document configuration and private HTTPS/VPN setup, operational limits, CUPS spool hygiene, troubleshooting, and supported-device evidence.
- [ ] Test restart and outage recovery, mobile test over 4G, and warehouse connection.
- [ ] Record realistic memory and network usage on Pi Zero 2 W.
- [x] Release v0.1.0 with checksummed binaries on GitHub.

## Software verification

Fedora x86_64 passed formatting, strict Clippy, fifteen Rust tests, five Python MCP tests, a separate isolated cupsd null-queue test (including missing and disabled queues), release restart checks and the Chromium workflow. The sample unit passed systemd-analyze verify with the local executable path. The dependency license metadata was reviewed locally (all permissive: MIT, Apache-2.0, BSD-3-Clause). GitHub Actions CI runs on every push and pull request. See [operations](operations.md) for limits and acceptance gaps.

## M4 — Agent-ready API

PrintFerry's next phase positions it as a print capability for AI agents and agentic systems. The REST API already exists; this milestone makes it complete and discoverable.

- [x] Add `GET /api/v1/printers` response with full capability details (paper sizes, max pages/copies, queue status) so agents can self-discover what's available.
- [x] Add `GET /api/v1/jobs/{id}` long-poll or retry-after semantics so agents can wait for job completion without tight polling loops.
- [x] Publish an OpenAPI 3.1 specification (`docs/openapi.yaml`) describing all API routes, auth, error codes and examples.
- [x] Document the API for agent integration: example curl calls, Python snippet, and an iOS Shortcut example.
- [x] Test the full agent workflow: discover printers → upload PDF → poll for completion → report result.

## M5 — MCP server

A lightweight MCP (Model Context Protocol) server that wraps the PrintFerry REST API, giving Claude Desktop and other MCP-compatible agents a `print` tool.

- [x] Implement `printferry-mcp` as a standalone component (Python) with tools: `list_printers`, `print_document`, `get_job_status`.
- [x] `print_document` accepts a local file path, plus optional printer/preset/copies parameters. Returns a job ID and status.
- [x] Ship MCP server configuration example for Claude Desktop (`claude_desktop_config.json`).
- [x] Test with MCP agent: list printers, print a shipping label PDF, and confirm job status.
- [x] Publish `printferry-mcp` as an installable package (pip).

## Later

- [ ] Job cancellation, PNG/JPEG support, and reliable durable idempotency.
- [ ] More thermal and ordinary printer hardware tests.
- [ ] Print preview in the web UI.
- [ ] Optional broader private-network deployments and installation packages.
- [ ] Multi-agent orchestration examples (e.g. order system agent triggers print agent).
- [ ] Windows Print Spooler adapter and direct IPP support for environments without CUPS.
