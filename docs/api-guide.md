# PrintFerry API guide

Base URL: your PrintFerry origin (e.g. `http://127.0.0.1:8787` locally, `http://192.168.1.50:8787` on LAN with `--bind`, or `https://print.example.com` with a reverse proxy).

All API routes require a Bearer token in the `Authorization` header. Generate credentials with:

```sh
printferry init credentials.toml
# prints: Operator password: ... API token: <TOKEN>

# Retrieve the token later
printferry show-token credentials.toml
```

## Discover printers

```sh
curl -H "Authorization: Bearer $TOKEN" $BASE/api/v1/printers
```

```json
{
  "demo": false,
  "max_pages": 25,
  "max_mib": 10,
  "max_copies": 10,
  "printers": [
    {
      "id": "Polono-PL60",
      "name": "Thermal label printer",
      "availability": "accepting",
      "presets": [
        { "id": "label", "paper": "100 × 150 mm", "media": "oe_100x150mm_100x150mm" },
        { "id": "shipping", "paper": "4 × 6 in", "media": "na_index-4x6_4x6in" }
      ]
    }
  ]
}
```

`availability` is `accepting`, `stopped`, or `unknown`.

## Print a document

```sh
curl -X POST \
  -H "Authorization: Bearer $TOKEN" \
  -F file=@label.pdf;type=application/pdf \
  -F queue=Polono-PL60 \
  -F preset=label \
  -F copies=1 \
  $BASE/api/v1/jobs
```

**Python:**

```python
import requests

r = requests.post(
    f"{BASE}/api/v1/jobs",
    headers={"Authorization": f"Bearer {TOKEN}"},
    files={"file": ("label.pdf", open("label.pdf", "rb"), "application/pdf")},
    data={"queue": "Polono-PL60", "preset": "label", "copies": "1"},
)
print(r.status_code, r.json())
```

Response (HTTP 202):

```json
{
  "id": "a1b2c3d4",
  "job_number": 42,
  "queue": "Polono-PL60",
  "preset": "label",
  "pages": 3,
  "copies": 1,
  "created": 1735488000,
  "demo": false,
  "submission": "accepted",
  "status": "unknown"
}
```

All four multipart fields (`file`, `queue`, `preset`, `copies`) are required. The file must be `application/pdf`.

## Check job status

```sh
curl -H "Authorization: Bearer $TOKEN" $BASE/api/v1/jobs/a1b2c3d4
```

Returns the same job object with an updated `status`: `queued`, `processing`, `completed`, `canceled`, `aborted`, `held`, `stopped`, or `unknown`.

List recent jobs:

```sh
curl -H "Authorization: Bearer $TOKEN" $BASE/api/v1/jobs
```

Returns `{"jobs": [...]}` (up to 10, newest first).

## Idempotency

Add an `Idempotency-Key` header (1–128 printable ASCII characters) to safely retry submissions:

```sh
curl -X POST \
  -H "Authorization: Bearer $TOKEN" \
  -H "Idempotency-Key: order-10755-label" \
  -F file=@label.pdf;type=application/pdf \
  -F queue=Polono-PL60 -F preset=label -F copies=1 \
  $BASE/api/v1/jobs
```

Same key + same payload returns the original receipt. Same key + different payload returns HTTP 409. Keys expire after 24 hours or process restart.

## Error handling

| Status | Code | Meaning |
|--------|------|---------|
| 400 | `invalid` | Bad input (missing field, invalid PDF, wrong preset) |
| 401 | `unauthorized` | Missing or invalid token |
| 403 | `csrf` | Browser CSRF failure (not relevant for API) |
| 409 | `conflict` | Idempotency key reused with different content |
| 413 | `too_large` | PDF exceeds `max_mib` |
| 415 | `type` | File is not `application/pdf` |
| 429 | `busy` | Rate limit or concurrent upload in progress |
| 502 | `unknown` | Submission sent but outcome uncertain — check job status before retrying |
| 503 | `unavailable` | Printer queue not accepting jobs |
| 504 | `unknown` | Request timed out — check job history |

All errors return `{"error": "<code>", "message": "<human-readable>"}`.

## Complete agent workflow example

A typical agent integration: discover printers, submit a document, and poll until done.

```python
import time, requests

BASE = "http://127.0.0.1:8787"
TOKEN = "your-api-token"
HEADERS = {"Authorization": f"Bearer {TOKEN}"}

# 1. Discover printers
printers = requests.get(f"{BASE}/api/v1/printers", headers=HEADERS).json()
queue = printers["printers"][0]["id"]
preset = printers["printers"][0]["presets"][0]["id"]

# 2. Submit a PDF with an idempotency key
r = requests.post(
    f"{BASE}/api/v1/jobs",
    headers={**HEADERS, "Idempotency-Key": "order-10755-label"},
    files={"file": ("label.pdf", open("label.pdf", "rb"), "application/pdf")},
    data={"queue": queue, "preset": preset, "copies": "1"},
)
job = r.json()
print(f"Submitted: {job['id']} — submission: {job['submission']}")

# 3. Poll for completion (safe to retry with same idempotency key)
while True:
    status = requests.get(
        f"{BASE}/api/v1/jobs/{job['id']}", headers=HEADERS
    ).json()
    if status["status"] in ("completed", "canceled", "aborted"):
        print(f"Final status: {status['status']}")
        break
    time.sleep(5)

# Note: 'completed' means the print system processed the job.
# It is NOT confirmation that paper was physically printed.
```

## Agent integration

AI agents can use this REST API directly with a Bearer token. The MCP server (`printferry-mcp`) exposes `list_printers`, `print_document`, and `get_job_status` tools — see [mcp/README.md](../mcp/README.md) for setup.

## iOS Shortcuts

Use the "Get Contents of URL" action with method POST, headers `Authorization: Bearer <token>`, and a multipart form body matching the curl example above.
