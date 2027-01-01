# Installation and operations

## Host setup

Run on a maintained Linux system. Install CUPS separately and keep the scheduler, PDF utilities, filters and drivers patched. Debian-family package names include cups, cups-client, cups-ipp-utils, poppler-utils and util-linux. Verify these absolute paths on the host.

```sh
ls /usr/bin/{lp,lpstat,ipptool,pdfinfo,prlimit}
lpstat -p -a
```

Use a dedicated non-root service account without printer administration, sudo or USB privileges. Configure queues outside PrintFerry. Require the local scheduler to accept that account on localhost port 631. Check exact case-sensitive names and available stock via lpoptions. Print a synthetic calibration sheet directly from the service account before using that queue. Verify margins, scaling at actual size, orientation, barcode quiet zones and scans on every stock. No drivers ship here.

## Build and configure

Build on Linux with stable Rust and Cargo.lock. Prefer building on a development host for the Pi.

```sh
cargo build --release --locked
rustup target add aarch64-unknown-linux-musl
CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld cargo build --locked --release --target aarch64-unknown-linux-musl
```

Use target/release/printferry on the build host or target/aarch64-unknown-linux-musl/release/printferry on ARM64 Linux. The static binary still needs the host utilities. To run locally with a real scheduler, work from a private terminal without session recording.

```sh
mkdir -p -m 700 secrets
target/release/printferry init secrets/credentials.toml
cp config.example.toml config.local.toml
```

Store both generated values in a password manager. The 0600 file contains an Argon2id password hash and the API token in plaintext. Init refuses to overwrite an existing file. Retrieve the API token later with:

```sh
target/release/printferry show-token secrets/credentials.toml
```

To replace an exposed or compromised token without restarting:

```sh
printferry rotate-token credentials.toml
```

This requires an interactive terminal and asks for confirmation. The running server detects the change within a few seconds. Then run setup again on each computer:

```sh
uvx --from "git+https://github.com/benitezhm/printferry@main#subdirectory=mcp" \
  printferry-mcp setup <url>
```

You can also click "Replace token" in the web UI next to the API token.

If you are running as a systemd service, run the command as the service user:

```sh
sudo -u printferry printferry rotate-token /var/lib/printferry/credentials.toml
```

Never use a real API token for demo testing.

Edit config.local.toml before running. Set origin to the exact browser origin without a trailing slash. Local HTTP requires http://127.0.0.1 and the configured port. Use the example's TOML shape. Define 1–8 printers with unique id matching CUPS and a readable name. Each has 1–8 presets with unique id, paper exactly as in the example and one verified CUPS media keyword. Remove untested entries. IDs and media begin with an ASCII letter or digit and permit letters, digits, dot, underscore and hyphen. The adapter requests one-sided printing and no scaling. CUPS drivers may ignore these requests. A4, A6, 102.3 × 152 mm (290 × 431 pt), 100 × 150 mm and 4 × 6 in are distinct portrait sizes. Maxima are 16 MiB per file, 50 pages and 50 copies. Defaults are 10 MiB, 25 pages and 10 copies.

```sh
target/release/printferry serve config.local.toml secrets/credentials.toml
```

The app listens on IPv4 loopback by default. For API integration see [the contract](spec.md#runtime-and-api-contract). Use an Authorization bearer header from a secret store and a fresh random Idempotency-Key per intended job. Preserve the same key across checks for an uncertain request. Never automatically resubmit.

## LAN or remote demo on Linux

Only use synthetic documents and separate demo credentials. Use HTTPS for production.

For a non-root boot service, install the executable at ~/.local/bin/printferry and create ~/.config/printferry with mode 0700. Run `~/.local/bin/printferry init ~/.config/printferry/demo.toml` in a private terminal and save the generated credentials. Copy [printferry.service](../deploy/printferry-demo.service) to ~/.config/systemd/user/ and run:

```sh
loginctl enable-linger "$USER"
systemctl --user daemon-reload
systemctl --user enable --now printferry.service
systemctl --user status printferry.service
```

By default, PrintFerry binds to `127.0.0.1`. To accept connections from other devices on the network, pass `--bind ADDRESS` with a LAN or VPN IP:

```sh
printferry serve config.toml credentials.toml --bind 192.168.1.50
```

Lingering starts the user's enabled services without an interactive login. Stop the demo with `systemctl --user disable --now printferry.service` before migrating to a production service. Disable lingering only if no other user services require it.

## Private deployment checklist

After approval, install the chosen binary as root-owned /usr/local/bin/printferry (0755). Create a system user and group named printferry with no login shell. Install the config as /etc/printferry/config.toml with owner root, group printferry, directory 0750 and file 0640. The credentials file lives in `/var/lib/printferry/credentials.toml` (the systemd `StateDirectory`), owned by the printferry user with mode 0600, so that `rotate-token` and the web UI can write to it without loosening `ProtectSystem=strict`. Review [the service](../deploy/printferry.service) on the target distribution, including address restrictions, PrivateDevices, memory cap and access to CUPS. Install it under /etc/systemd/system as a starting point, reload systemd, then customise with a drop-in (see below) for `--bind`, credential paths and any other site-specific settings. Enable and start printferry.service. Verify restart after failure and reboot before a pilot.

### Migrating credentials to the state directory

This is only needed if the service cannot write to its current credentials folder (e.g. credentials in `/etc/printferry/` under `ProtectSystem=strict`). Check with:

```sh
sudo -u printferry test -w /etc/printferry && echo writable || echo read-only
```

If read-only, move credentials and add a systemd drop-in:

```sh
sudo mkdir -p /var/lib/printferry
sudo mv /etc/printferry/credentials.toml /var/lib/printferry/
sudo chown printferry:printferry /var/lib/printferry/credentials.toml
sudo chmod 600 /var/lib/printferry/credentials.toml
```

Then create a drop-in that adds the state directory and updates the credentials path. Do **not** copy the supplied service file over the installed one — it may remove `--bind` or other local customisations.

```sh
sudo systemctl edit printferry.service
```

Add the following (adjust the config and credentials paths to match your install):

```ini
[Service]
StateDirectory=printferry
StateDirectoryMode=0700
ExecStart=
ExecStart=/usr/local/bin/printferry serve /etc/printferry/config.toml /var/lib/printferry/credentials.toml
```

The blank `ExecStart=` clears the original command before setting the new one. Reload and restart:

```sh
sudo systemctl daemon-reload
sudo systemctl restart printferry.service
```

### Enabling LAN or VPN access

The supplied service file restricts traffic to localhost (`IPAddressAllow=localhost`, no `--bind`). To accept connections from a private network, create a drop-in:

```sh
sudo systemctl edit printferry.service
```

```ini
[Service]
ExecStart=
ExecStart=/usr/local/bin/printferry serve /etc/printferry/config.toml /var/lib/printferry/credentials.toml --bind 192.168.1.50
IPAddressAllow=192.168.1.0/24
```

Replace the bind address and allowed range with your LAN or VPN subnet. For a NetBird/Tailscale VPN address:

```ini
[Service]
ExecStart=
ExecStart=/usr/local/bin/printferry serve /etc/printferry/config.toml /var/lib/printferry/credentials.toml --bind 100.99.61.170
IPAddressAllow=100.64.0.0/10
```

Reload and restart after editing:

```sh
sudo systemctl daemon-reload
sudo systemctl restart printferry.service
```

Verify with `curl http://<bind-address>:8787/healthz` from another device on the same network.

Use a same-host private HTTPS reverse proxy with a trusted certificate. Configure origin to match its external HTTPS origin including any nonstandard port. Forward the original path and Origin to loopback, preserve Authorization and cookies, disable caching, request-body logging and disk buffering, and cap bodies at the selected file limit plus 16 KiB multipart overhead. Set connection and request deadlines and restrict allowed hosts. Do not expose port 631 or 8787 externally. Only allow approved devices to reach the private HTTPS port. For example, a NetBird policy can allow an operator group to reach the gateway on TCP 443. Remove broad peer access and test denial from outside the group. No VPN software is required by the app. Do not use plain HTTP off host.

## Privacy and troubleshooting

- GET /healthz returns ok. GET /readyz checks utility presence. Use the authenticated printer list to check scheduler availability. Unknown means the queue could not be verified. Check exact names, local TCP access, lpstat output in the C locale and service permissions. A queue accepting work may still have an offline device.
- Uploads stay in app memory, then go to utilities on stdin. The app does not store files, filenames or document logs. Inspect proxy temporary storage and CUPS separately. Review PreserveJobFiles No and a short PreserveJobHistory interval appropriate for local policy. Pending jobs need spool storage. Restrict spool and log access, verify document removal after completion, and account for swap and backups. Purged or private job attributes can produce unknown status.
- PDF rejection can indicate a missing utility, a resource limit, a malformed or encrypted document, a nonzero box origin, rotation or a different page size. Export exact portrait media without cropping. Structural inspection cannot guarantee a safe or renderable PDF.
- Each CLI call has an eight-second wall deadline, six CPU seconds, 128 MiB address space and capped output. Requests time out after 60 seconds. A busy service returns 429. If a submission is uncertain, check CUPS and physical output before any manual reprint. Only the most recent ten service jobs are shown. Deduplication ends at restart, 24 hours or eviction at 256 records. CUPS can continue processing through an application restart.
- For service failures inspect systemctl status printferry and journalctl -u printferry locally. Check file permissions, origin and port conflicts. Share only redacted diagnostics. Sign-in requires the exact origin, JS and cookies. HTTPS uses Secure cookies.

## Evidence and remaining acceptance

Fedora x86_64 checks covered generated credentials, process restart, isolated CUPS submission and status with a null backend, and Chromium at 320, 390, 768 and 1440 CSS pixels. ARM64 Linux was cross-built only. No physical printer, iOS Safari, deployed systemd sandbox, warehouse network, 4G failover or Pi resource benchmark has been validated. Complete the [acceptance checklist](spec.md#9-acceptance-criteria) on site before making compatibility claims. Before distribution review dependency notices, include the required license texts and complete security and release review.
