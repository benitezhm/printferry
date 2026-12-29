# PrintFerry — MVP specification

Version: 0.1 (software MVP)
Date: 2026-12-28

## 1. Product and target

PrintFerry is a small self-hosted gateway that makes existing CUPS printers usable from mobile browsers, REST clients, and AI agents over an authenticated private connection. It is not a printer driver, remote-access service, document management system, or replacement for CUPS.

The initial acceptance environment is Raspberry Pi Zero 2 W: ARM64 Linux, 512 MB RAM, 32 GB microSD, USB thermal label printer, and an intermittent/low-data 4G uplink. The primary workflow is printing shipping-label PDFs; another CUPS queue may later handle A4 invoices.

Target users: a trusted small team, Raspberry Pi enthusiasts, home users, and developers who want to give their AI agents (Claude, etc.) the ability to print physical documents. No multi-tenant SaaS.

## 2. Design decisions

| Area | Decision |
|---|---|
| Language | Stable Rust, 2024 edition |
| HTTP | Axum + Tokio |
| UI | Server-rendered HTML, CSS, minimal JS; HTMX optional, bundled if used |
| Printing | Existing local CUPS; initially use a narrow command adapter for submission and IPP or CUPS commands for inspection |
| Deployment | One released binary plus configuration and systemd service; arm64 and x86_64 Linux |
| Persistent state | No required database in v0.1; CUPS owns the queue. Minimal in-memory session and request-deduplication state |
| Network | Loopback with trusted reverse proxy for remote access, plus explicit VPN-only demo mode; no external CDN or telemetry |
| License | Apache-2.0, pending maintainer confirmation before first public release |
| Repository | Personal GitHub account; never embed deployment credentials or customer data |

Use maintained dependencies and commit Cargo.lock after compilation. The exact dependency versions and IPP client library should be selected during implementation and verified experimentally, not predeclared as tested.

## 3. User journeys

### 3.1 Print a shipping label

1. Open a bookmarked PrintFerry URL on a phone connected to the private network.
2. Authenticate as an authorised operator.
3. Choose a PDF from Files or another app.
4. Choose the thermal label queue and configured media preset (e.g. actual 100 × 150 mm stock).
5. Confirm destination, size and copy count; default to one.
6. Submit. Show the CUPS job identifier and state; provide a refresh action.
7. A failed or ambiguous submission is clearly distinguishable from a successful queue submission.

Selecting a PDF sends its bytes to the authenticated same-origin POST /ui/inspect endpoint. Enforce CSRF, a 30/minute inspection limit and the same upload, subprocess and page bounds as submission. Return only pages and paper. Discard the document after inspection. The browser displays page count and paper size, automatically selecting a unique compatible preset on the current queue. Require manual selection for duplicate matches and suggest a different queue when necessary. Never switch printers or print automatically. Explicit submission transfers the PDF again for independent validation. This costs a second transfer on low-bandwidth connections and avoids retaining pending documents.

A batch has one label per portrait page. Validate all pages against the same preset and submit the original PDF once, preserving order. Copies apply to the entire PDF. Show page and copy counts separately. Keep standard A6 (105 × 148 mm) distinct from 290 × 431 pt carrier labels (approximately 102.3 × 152 mm), 100 × 150 mm and 4 × 6 in. Do not resize or split sheets.

### 3.2 Print an A4 document

Choose an ordinary document queue and its A4 preset. A4 is supported in the data model but does not block the label-first physical MVP. Test it when a compatible document printer is available.

### 3.3 Integrate another application

An authenticated API client uploads the same PDF and specifies an approved queue/profile. It receives a job ID and can query its status. The API can later be called from an iOS Shortcut, a warehouse tool, or a backend service that has private network access. No public webhook or third-party cloud is required.

### 3.4 Agent printing via MCP

An AI agent (e.g. Claude Desktop, a custom agent using the Claude API, or any MCP-compatible client) discovers available printers and their capabilities, submits a PDF for printing, and monitors job status — all through the MCP protocol. The MCP server is a lightweight wrapper around the REST API and runs alongside PrintFerry. The agent needs only private network access and a valid API token. This enables workflows where an order management agent can automatically print shipping labels without human intervention beyond initial setup.

## 4. Functional scope

### Must have

- Operator login; server-side authorisation for all printing and queue inspection.
- List configured/allowlisted CUPS queues and readable queue state.
- Mobile HTML form with a native file picker, queue/preset selector, copy count, explicit print action, and helpful errors.
- PDF-only v0.1: maximum 10 MiB by default, configurable bounded maximum; one upload at a time by default. Page limit configurable with a conservative default (e.g. 25); reject oversized or unreadable PDFs before submission where supported.
- Reject unsupported content, malformed PDFs, and disallowed print settings. Validate output-affecting settings server-side.
- Operator-selectable named presets: thermal label and A4. Each preset maps to administrator-controlled CUPS options specific to its queue.
- Show a CUPS job identifier, submission result, and observable queue/scheduler state. Provide a recent jobs view scoped to the service account and configured queues.
- Versioned APIs with bearer authentication independent of browser sessions.
- Idempotency for repeat requests while the bounded in-memory deduplication cache survives; concurrent requests with the same key cannot generate multiple jobs. Never silently retry if CUPS may already have accepted a job. Document that a process restart or expired key can defeat this guarantee; durable idempotency is a later enhancement.
- Temporary uploaded file cleanup, including failures and stale files. Do not retain or log user documents or original filenames.
- systemd startup/restart, readiness check, useful diagnostics, and documented installation.

### Should have, after working label MVP

- Cancellation of jobs submitted by PrintFerry (not arbitrary CUPS jobs).
- PNG/JPEG input with explicit print size and orientation, converted safely.
- User-friendly job state polling with backoff and refresh only while the UI is open.
- Optional downloadable ARM64 and x86_64 release builds, checksum and installation guide.

### Should have, after agent API

- MCP server (`printferry-mcp`) exposing `list_printers`, `print_document` and `get_job_status` tools for Claude Desktop and other MCP clients.
- OpenAPI 3.1 specification for the REST API so any agent framework can auto-generate a print tool.
- Agent-friendly printer discovery: capabilities, paper sizes, status in a single call.

### Not in v0.1

- Driver installation or device discovery/admin from the web UI.
- Native AirPrint forwarding across VPNs.
- Office document conversion; arbitrary executable, PostScript, raw printer-language or URL-fetch uploads.
- Long-term document storage, automatic reprints, payment, multi-site orchestration, scan workflows, an app marketplace or public print endpoint.
- User management, RBAC beyond trusted operators and API tokens, automatic Wix integration, offline cloud queue or a custom VPN.

## 5. Printing contract

The printing layer owns the interaction with CUPS behind a testable trait.

- Use the existing local CUPS instance. Administrators create and verify printer queues separately. The application cannot install drivers, mutate system-wide queue settings, use sudo or access raw USB.
- Validate a destination and a preset against configuration; never concatenate user strings into commands. If using the CUPS CLI, launch the absolute executable with explicit arguments using Rust process APIs, not a shell. Feed a bounded temporary document or stdin; use a service-generated opaque job title.
- Use a timeout, bounded output and a concurrency limit. On timeout, treat outcome as unknown, not as proof no print was submitted.
- Resolve status using CUPS/IPP data; use a stable application representation such as queued, processing, stopped, canceled, completed, aborted, unknown. Do not infer completion when the job has disappeared or history is purged.
- A CUPS-completed state is not a guarantee of physical paper output, correct barcode or delivery. Preserve this distinction in UI/API and support documentation.
- Report printer availability honestly; unsupported offline/low-paper feedback should be unknown, not online.
- Media size, scaling, rotation and margins come from the admin-approved preset and actual printer capabilities. 100 × 150 mm and 4 × 6 in (101.6 × 152.4 mm) are distinct formats. Never silently crop, rotate or fit a shipping label to the wrong media. Reject a mismatched PDF when page geometry is known; otherwise show a warning and require confirmation. Test orientation, dimensions, barcode scanning and quiet zones on actual stock. No untested common CUPS option name should be assumed to provide identical results for every printer.

## 6. API

The v1 JSON contract is defined below.

| Method | Route | Behaviour |
|---|---|---|
| GET | /healthz | Liveness; no printer, host or document details |
| GET | /api/v1/printers | Authenticated allowlisted queues, states and configured media presets |
| POST | /api/v1/jobs | Authenticated multipart PDF + queue ID + preset ID + copy count; optional Idempotency-Key |
| GET | /api/v1/jobs/{id} | Authenticated status of a PrintFerry-submitted job |
| GET | /api/v1/jobs | Recent service-owned jobs |
| POST | /api/v1/jobs/{id}/cancel | Planned after successful physical test; only service-owned jobs |

Submission returns HTTP 202 after CUPS accepts the job, with a typed job ID. Use 400/413/415 for invalid or oversized uploads, 401/403 for auth, 409 for conflicting idempotency key (same key, different content/options), 429/503 for busy/unavailable, and explicit unknown-outcome errors for ambiguous submission. Return structured error codes and human-readable guidance; do not reveal internal command output or credentials.

The API token is never a query parameter or client-side embedded secret. Browser sessions are separate: no reliance on a token pasted into every request.

## 7. Security and privacy requirements

Threat model: unauthorised network peers, malicious/unintended PDF inputs, forged requests, duplicate printing, secret leakage and exposure of customer shipping data.

- Default to 127.0.0.1; no listening on all interfaces by default. Require explicitly configured private bind or trusted reverse proxy. Do not expose CUPS administrative ports to the Internet. Document NetBird policy groups as one optional deployment, not an app requirement.
- Use TLS in normal network deployments (e.g. trusted private HTTPS reverse proxy). A documented explicit VPN-only HTTP lab mode may be used for testing because the VPN tunnel is encrypted; browser warnings remain and this is not public or general-LAN HTTPS. Disable unsafe broad binding in this mode. Deployment must restrict network peers to approved devices/ports.
- Require strong preconfigured operator credentials and hashed secret storage (Argon2id for human passphrases; cryptographically random API tokens, stored as hashes). No default credential, no secret in command-line arguments, logs, build artifacts or Git.
- Use random session IDs, bounded expiring sessions, HttpOnly/SameSite cookies, Secure cookies over HTTPS, CSRF token and origin validation for state changes, login throttling, and expiry/logout. Do not trust client-supplied identity headers unless received from an explicitly trusted proxy on an isolated local connection. Restrict CORS by default.
- Enforce body, page, request rate and copy limits on the backend, including unauthenticated request rejection before processing large bodies, bounded subprocess time and memory, MIME/signature checks and limited PDF parsing. Validation does not make an arbitrary PDF safe: keep rendering/filter dependencies patched and run with minimal privileges.
- Run as a dedicated non-root service account without lpadmin; restrict filesystem IO, temp file permissions, optional systemd sandboxing, and only the hardware permissions CUPS itself requires. Review sandbox compatibility on target OS before rollout.
- Store temporary files securely with unpredictable server-generated names and owner-only permissions; remove after accepted or rejected submission and clean stale files on startup. Review CUPS spool policy separately: disable preservation of completed document files when supported/appropriate and document the retention limits for pending spool files and job metadata. No document history/download feature in v0.1.
- Avoid original PDF filenames, content, user tokens or identifying shipping data in job titles, logs, sample files, screenshots and tests. Log event IDs and bounded technical status only.
- Restrict public project files to generic sample values; no real private addresses, Wi-Fi credentials, VPN IPs, QR codes, auth URLs or orders. Do not commit proprietary printer software.

## 8. Operational constraints

- Baseline target: Pi Zero 2 W with 512 MB; aim for <= 40 MiB application RSS at idle and <= 100 MiB under a single bounded upload, excluding CUPS/OS/VPN; these are targets, not measured performance. Measure during physical tests and adjust concurrency if needed.
- Low bandwidth: local static assets, no CDN, telemetry, unsolicited requests or external data fetching; job polling stops when inactive.
- A brief outage or reboot should not require a human to restart the service. When CUPS is unavailable, respond clearly and remain restartable. Queued work belongs to CUPS; no automatic replay of ambiguous API requests.
- Install updates initially over unmetered networking. Plan maintenance and backups of non-secret configuration on a trusted host.
- No unsupported claim about Polono or Brother compatibility. Actual supported models and driver setup must be documented from a successful physical test.

## 9. Acceptance criteria

1. Configure target printer manually in CUPS; print a known generic test PDF with lp from the Pi.
2. Access PrintFerry from a mobile browser on the local/private network; authenticate, upload a valid PDF and select the correct queue/preset.
3. Physically print a label at the intended dimensions; scan the barcode and inspect quiet zones/margins. Test a representative multi-label PDF if supported by that queue.
4. Verify accepted job ID and observe status through UI and API. Test printer disconnected, disabled queue, invalid file, oversized upload, unsupported preset, same idempotency key and repeated button press.
5. Reject anonymous and unauthorised requests, forged cross-origin form submissions, excessive copies, arbitrary printer arguments and requests to another user's/unconfigured queues.
6. Verify app temporary document cleanup after success and failure; confirm CUPS file-history settings and absence of PII in application logs.
7. Reboot Pi; verify CUPS and PrintFerry recover and the private VPN restores connectivity if used.
8. Test phone over mobile data (Wi-Fi disabled) with private network active. Restrict network policies and verify the service cannot be accessed outside the approved network. Test actual warehouse router, mobile connection and power recovery before production use.
9. Record RAM, idle network data, label size and print duration with real hardware; don't claim performance or compatibility until measured.

## 10. Open questions and release gate

- Exact Polono model, USB device ID, driver protocol, CUPS queue name, label stock dimensions and verified options.
- Confirm label scaling/mismatch behaviour with synthetic and real representative shipping PDFs; sanitize any test artifact.
- Choose production private HTTPS/reverse proxy approach; HTTP demo is not the final security plan.
- Determine appropriate CUPS job-history retention and remote operators' access policy.
- Confirm Apache-2.0 license and maintenance expectations before publishing.
- Choose precise implementation libraries after compile/test on Fedora and arm64.

The first public release must have passing CI, documented installation, explicit tested/untested compatibility, reproducible physical test results with non-sensitive sample data, and a security review. No customer data should be included.

## 11. Authoritative interface brief

Design a minimal professional developer tool with neutral surfaces, a restrained teal accent, subtle borders and shadows, generous whitespace, clear typography and shared CSS tokens for colour, spacing and radii. Use purposeful icons, no decorative filler, gradients or dashboard metrics. Offer light, dark and system themes with a persistent local preference.

Start with iPhone, then adapt spacing and columns for iPad and desktop. Make the print form the primary action. Provide a prominent native PDF chooser with drag and drop, visible destination and availability, named paper preset and copy count. Provide accessible labelled controls, keyboard focus, readable contrast and comfortable touch targets. Distinguish simulation throughout. Show upload and submission progress, actionable errors, success, empty and loading states and recent jobs with accurate scheduler status and refresh. Every control must work.

Serve HTML from Rust with local CSS and minimal JavaScript for interaction. Keep mobile transfers small. No required Node runtime, external assets, analytics or telemetry.

## 12. Implementation decisions

The app holds one bounded multipart upload in memory and streams it to Poppler pdfinfo and lp over stdin. No app document directory or stale upload cleanup is needed. Require complete, unencrypted, portrait PDFs with verifiable matching MediaBox and CropBox on every page, zero origin and rotation (under 0.8 pt tolerance). Fail closed on inspection errors. This is structural inspection, not full rendering or sanitization. Each queue preset specifies a named stock and verified media keyword. Request one-sided output with print-scaling=none. Require a physical calibration before enabling a queue in production.

Use local lpstat for scheduler acceptance, lp for submission and ipptool job attributes checked against the random job title for status. CLI calls run without a shell under prlimit with capped output and deadlines. Demo simulates acceptance and progresses to completion without invoking CUPS.

### Runtime and API contract

- Bind only 127.0.0.1 by default. Use the exact configured origin, HTTPS for remote production access. The explicit Linux demo option `--demo HASH_FILE --vpn-only DEVICE IPV4` binds to both the specified VPN device and its specific RFC 1918 or shared IPv4 address. It uses that HTTP origin for CSRF checks. Require an encrypted VPN with restricted peers. No fallback to a wildcard interface. This exception is unavailable with real printing. The service ignores forwarding headers. Demo requires an explicit flag and uses synthetic queues with the same validation, authentication and limits.
- Browser login uses an operator password, an exact Origin check and a required custom header (no cross-origin preflight permission). Further browser writes require the session-specific random CSRF token as well. Up to 32 server sessions expire after eight hours. API routes only accept Authorization with a Bearer token. Global per-minute limits are eight login attempts, 30 submissions and 240 authenticated operations including login. One password verification, one upload and two inspection requests can run concurrently.
- GET /readyz checks utility presence without scheduler details. GET /api/v1/printers returns demo (boolean), max_pages, max_mib, max_copies (integers) and printers (array). Each printer has id, name, availability (accepting, stopped or unknown) and presets (array of id, paper and media strings). Acceptance describes the scheduler only.
- POST /api/v1/jobs requires exactly four multipart fields. Use file (application/pdf), queue and preset (configured IDs), and copies (positive integer within limit). Optional Idempotency-Key accepts 1–128 printable non-space ASCII bytes. A concurrent upload receives 429. Once recorded, the same key and payload return the original receipt, including ambiguous results. A different payload returns 409. Entries expire after 24 hours, eviction beyond 256 entries or restart, whichever comes first.
- POST 202 and GET /api/v1/jobs/{id} return a job object. GET /api/v1/jobs returns an object with jobs (up to ten newest). The shared operator history covers this process only. Job fields are id (opaque string), job_number (scheduler or simulated integer, null when uncertain), created (Unix seconds), queue, preset, pages (positive integer per PDF), copies, demo, submission (accepted or unknown) and status (queued, held, processing, stopped, canceled, aborted, completed or unknown). The receipt starts at unknown until a GET observes the scheduler. Never interpret completed as physical confirmation.
- Application errors carry error and message strings. Ambiguous submissions return 502 with error unknown and id when available. Request deadlines may return 504. Check job history and CUPS independently if a response is lost. No automatic replay.
