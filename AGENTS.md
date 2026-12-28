# PrintFerry development instructions

- Read README.md and docs/spec.md before coding; follow docs/roadmap.md in milestone order.
- Use stable Rust (2024 edition), Axum, Tokio, server-rendered HTML, and a small set of maintained dependencies. Keep the 512 MB Pi Zero 2 W target in mind.
- Do not implement or bundle drivers. Delegate printing to the local CUPS scheduler; abstract printing behind a trait with a fake for tests.
- Secure by default: loopback bind, no unauthenticated print submission, no shell interpolation, no arbitrary CUPS options, no privileged application process, no default credentials, bounded uploads/subprocesses, no document retention. See section 7 of the specification.
- Design for a private network without making a VPN provider a code dependency. No external frontend CDN, telemetry, or cloud requirement.
- Keep visible job status accurate: accepted by CUPS is not physical proof of printing. Treat ambiguous submissions as unknown and do not auto-retry.
- Commit small vertical slices, update spec/roadmap for material changes, and use synthetic fixtures only. Do not place real secrets or personal shipping data in repository files or logs.
- Once code exists, run rustfmt, Clippy, tests and Linux builds before marking work complete. If an environment cannot run a required test, say so explicitly.
- Do not mark the Polono, Brother, other hardware, or ARM64 performance as tested without recorded real evidence.
- Ask before publishing a release, changing licensing, widening network exposure or deploying to a production machine.
