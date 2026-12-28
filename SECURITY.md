# Security policy

PrintFerry is currently in design/prototype planning and is not production-ready.

Before deployment, follow the security, privacy and operational requirements in docs/spec.md. Use a private network, authenticate all print and queue operations, keep CUPS and PDF filters patched, and run as a dedicated non-root service account. Do not expose unauthenticated CUPS or PrintFerry services to a public network.

Report vulnerabilities privately through GitHub private vulnerability reporting once the maintainer has enabled it. Do not post passwords, auth links, private network details, customer documents, or exploitable reproduction material in public issues. The maintainer should enable private reporting and provide a contact path before the first public release.
