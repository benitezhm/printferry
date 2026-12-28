# PrintFerry

**Private printing from any browser.**

PrintFerry is a lightweight, self-hosted web gateway for CUPS. Send a PDF to a configured printer from a phone, tablet, desktop, or integration without installing a device-specific printing app or using a public document-upload service.

The first use case is a small warehouse with a Raspberry Pi Zero 2 W and a thermal shipping-label printer. The project is printer- and VPN-agnostic: any compatible CUPS queue can be used, including ordinary document printers.

> Status: unreleased software MVP. The demo and a disposable CUPS null queue have been exercised on Fedora x86_64. Physical printers and Pi performance remain unverified.

## Try the demo

On Linux, use a non-root account with stable Rust (2024 edition), Poppler's `pdfinfo` and util-linux `prlimit`. On Fedora the utility packages are `poppler-utils` and `util-linux-core`. On Debian use `poppler-utils` and `util-linux`.

```sh
cargo run --locked -- --demo
```

Open [PrintFerry on loopback](http://127.0.0.1:8787) and use the temporary password printed in the interactive terminal. Keep the terminal private. Choose [label.pdf](fixtures/label.pdf) with Label printer and 100 × 150 mm, [4x6.pdf](fixtures/4x6.pdf) with the 4 × 6 in preset, or [a4.pdf](fixtures/a4.pdf) with Office printer. Choose copies and press **Print document**. Demo jobs progress from queued to processing to completed in about eight seconds. Demo never contacts CUPS. Stop with Ctrl+C. A new demo generates fresh credentials.

For real queues, read the [installation and operations guide](docs/operations.md). Only use calibrated media settings. A completed scheduler job does not confirm physical output.

### Print several labels from one PDF

Choose **Label printer** and drop a PDF. PrintFerry checks every page and selects the matching preset automatically. If the printer lacks that size, choose the suggested printer. If multiple presets match, choose one by ID. Try [two 290 × 431 pt labels](fixtures/carrier-pair.pdf) with **102.3 × 152 mm** or [five standard A6 labels](fixtures/a6-batch.pdf) with **A6** (105 × 148 mm). Leave **Copies of PDF** at **1** to print each page once. The entire document is one job, up to 25 pages by default. Recent jobs shows both pages and copies. Mixed sizes are rejected.

## Goals

- Mobile-first PDF upload and explicit destination selection.
- Reliable thermal-label presets that preserve physical dimensions and barcode readability.
- A small Rust service that delegates spooling, device drivers and print-job management to CUPS.
- A private, authenticated HTTP API for future automation and iOS Shortcuts.
- Runs on arm64 Linux, including a Raspberry Pi Zero 2 W, without a required container, database, or Node.js runtime.

## Architecture

```text
Phone / tablet / desktop / integration
        |
 Private network (VPN or trusted LAN)
        |
 Authenticated PrintFerry web UI / API
        |
 Local CUPS service (IPP / CUPS CLI)
        |
 Configured label or document printer
```

A VPN is one way to provide connectivity. PrintFerry must not depend on a particular VPN provider or communicate with a vendor cloud.

## Development

- [MVP specification](docs/spec.md)
- [Implementation roadmap](docs/roadmap.md)
- [Contributor and coding-agent instructions](AGENTS.md)
- [Security policy](SECURITY.md)

The binary embeds the HTML, CSS and JavaScript. No runtime Node.js, database or container is required. The demo and real adapter share the same validation, API and web interface.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
python3 tests/restart.py target/release/printferry
sh tests/cups.sh
```

The restart check needs port 8787 free. The separate CUPS check needs cupsd and its CLI utilities, a non-root user and free loopback port 18631. It runs a temporary scheduler with a synthetic null destination under target/. For the optional browser check, run the demo and use a separate development shell with Playwright and Chromium installed. Read the temporary password into PF_PASSWORD without shell history, then run `node tests/browser.cjs` with that variable exported. Set CHROMIUM for a custom executable. Screenshots go to target/. Regenerate the synthetic Code 39 fixtures with `python3 fixtures/generate.py`.

## License

Apache License 2.0 (see [LICENSE](LICENSE)). Third-party dependencies and printer drivers retain their own licenses; PrintFerry does not redistribute proprietary drivers.
