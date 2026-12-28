# Implementation roadmap

Work in small, testable milestones. Commit each independently, with clear acceptance criteria. Scope is deliberately label-first.

## M0 — Repository and hardware validation

- [ ] Create personal GitHub repository `printferry`; confirm visibility and license.
- [ ] Record printer model and USB IDs; create and test a CUPS queue on the Pi.
- [ ] Determine actual media presets and verify generic shipping-label PDF scale and barcode.
- [ ] Test remote browser over cellular with VPN connected; restrict peer-to-peer access rules.
- [ ] Preserve deployment configuration locally; never commit secrets.

## M1 — Minimal Rust application

- [ ] Initialize Cargo project; define config, domain structs, print adapter trait and fake adapter.
- [ ] Implement local CUPS submission with validated queues/presets, bounded safe subprocess handling and timeout semantics.
- [ ] Implement queue discovery/status and job lookup; verify on CUPS and simulate failures in unit tests.
- [ ] Implement PDF limits and temporary-file handling.
- [ ] Implement local development server and non-production smoke-test upload path; no unauthenticated network release.
- [ ] Test on x86_64 Fedora and aarch64 Linux.

## M2 — Usable private MVP

- [ ] Operator auth, rate limiting, session expiry, CSRF and private deployment settings.
- [ ] Mobile-friendly UI, accessibility labels, upload, print preset, copy count and status view.
- [ ] Versioned API token authentication, idempotency and job routes.
- [ ] Tests: valid print, malformed/oversize PDF, invalid queue/preset, duplicate concurrent request, unknown submission outcome, auth and cross-origin cases.
- [ ] Validate actual label dimensions and barcode readability on hardware.
- [ ] Publish a simple synthetic label test fixture with no third-party brands or personal data.

## M3 — Packaging and pilot

- [ ] Add systemd example with non-root service account, restart and reviewed hardening options.
- [ ] CI: cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test, dependency audit/license review, Linux build for x86_64 and aarch64.
- [ ] Document configuration and private HTTPS/VPN setup, operational limits, CUPS spool hygiene, troubleshooting, and supported-device evidence.
- [ ] Test restart and outage recovery, mobile test over 4G, and warehouse connection.
- [ ] Record realistic memory and network usage on Pi Zero 2 W.
- [ ] Release v0.1.0 with checksummed binaries once the acceptance criteria are met.

## Later

- [ ] Job cancellation, PNG/JPEG support, and reliable durable idempotency.
- [ ] More thermal and ordinary printer hardware tests.
- [ ] iOS Shortcut and example order-system integration.
- [ ] Optional broader private-network deployments and installation packages.
