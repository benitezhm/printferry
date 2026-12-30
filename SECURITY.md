# Security policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.1.x   | Yes       |

PrintFerry is early-stage software. It has been tested on Fedora x86_64 with an isolated CUPS null queue and cross-built for aarch64 Linux. The security model is designed for private networks with trusted operators. See [docs/operations.md](docs/operations.md) for deployment guidance and known acceptance gaps.

## Reporting a vulnerability

Report vulnerabilities privately through [GitHub private vulnerability reporting](https://github.com/benitezhm/printferry/security/advisories/new). Do not post passwords, auth links, private network details, customer documents, or exploitable reproduction material in public issues.

## Deployment guidance

Before deployment, follow the security, privacy and operational requirements in [docs/spec.md](docs/spec.md). Use a private network, authenticate all print and queue operations, keep your print system and PDF filters patched, and run as a dedicated non-root service account. Do not expose unauthenticated services to a public network.
