# PrintFerry

**Private printing from any browser.**

PrintFerry is a proposed lightweight, self-hosted web gateway for CUPS. Send a PDF to a configured printer from a phone, tablet, desktop, or integration without installing a device-specific printing app or using a public document-upload service.

The first use case is a small warehouse with a Raspberry Pi Zero 2 W and a thermal shipping-label printer. The project is printer- and VPN-agnostic: any compatible CUPS queue can be used, including ordinary document printers.

> Status: design and MVP planning, not yet an implemented or released application. Hardware compatibility and performance remain to be tested.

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

There is no runnable application yet. Start by validating PDF printing directly through a configured CUPS queue, then implement the roadmap.

## License

Apache License 2.0 (see [LICENSE](LICENSE)). Third-party dependencies and printer drivers retain their own licenses; PrintFerry does not redistribute proprietary drivers.
