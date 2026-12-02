# Penpot Self-Hosted Workspace

Self-hosted **Penpot (2.18)** running on **WSL2 (Ubuntu 26.04)** with **Docker Engine + Compose**, a **Caddy local HTTPS reverse proxy**, **WASM/WebGL rendering (`render-wasm`)**, **Mailpit** catch-all local email, and a built-in Rust **`fig-importer`** sidecar + Penpot Plugin for direct Figma (`.fig`) imports.

---

## Quick Start (Daily Usage)

If you have already completed [First-Time Setup](#first-time-setup-windows-11--wsl2), use these commands from Windows PowerShell to run and manage Penpot.

### Start Penpot

> **Important (WSL2 auto-suspend):** Running a one-shot `wsl -d penpot -- bash -c "... docker compose up -d"` exits as soon as `up -d` finishes. When zero active `wsl.exe` sessions remain attached, Windows automatically stops the `penpot` WSL2 distro after ~8 seconds, shutting down Docker and Penpot. Use one of the keep-alive commands below instead.

* **Keep a terminal window open while working** (`Ctrl+C` or closing the window detaches):
  ```powershell
  wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot up -d && echo 'Penpot running at https://penpot.local (keep this window open)' && exec sleep infinity"
  ```

* **Or run detached in the background** (no terminal window left open):
  ```powershell
  Start-Process -WindowStyle Hidden wsl.exe -ArgumentList '-d', 'penpot', '--', 'bash', '-c', 'cd /mnt/g/penpot && docker compose -p penpot up -d && exec sleep infinity'
  ```

### Frequently Used Commands

| Action | Command (PowerShell) |
| :--- | :--- |
| **Check running containers** | `wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot ps"` |
| **Tail service logs** | `wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot logs -f caddy penpot-backend fig-importer"` |
| **Rebuild `fig-importer` after edits** | `wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot up -d --build fig-importer"` |
| **Stop all containers cleanly** | `wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot down"` |
| **Shut down WSL2 & free RAM** | `wsl -t penpot` |
| **Verify active WSL distros** | `wsl -l -v` |

### Local Service URLs

| Service | URL | Notes |
| :--- | :--- | :--- |
| **Penpot App** | `https://penpot.local` | Trusted local HTTPS via Caddy |
| **Figma Importer (Standalone UI)** | `https://penpot.local/fig-importer/` | Reuses your browser Penpot session cookie |
| **Figma Importer (Plugin Manifest)** | `https://penpot.local/fig-importer/manifest.json` | Install inside Penpot (`Ctrl+Alt+P`) |
| **Mailpit Catch-All Inbox** | `http://localhost:8025` | Captures password resets & team invites locally |

---

## Importing Figma (`.fig`) Files

This repository includes **`fig-importer`**, a Rust/Axum sidecar built on [Figma2Penpot](https://github.com/danialshirali16/Figma2Penpot) that parses local Figma `.fig` archives, converts them into validated `.penpot` v3 archives in memory, and imports them directly into your Penpot projects without external services or manual API tokens.

First, export your design from Figma via **File → Save local copy…** to get a `.fig` file.

### Option 1: Inside the Penpot Editor (Recommended)

1. Open any design file in `https://penpot.local` and open **Plugins** (`Ctrl+Alt+P` or the puzzle icon on the top toolbar).
2. Paste the local manifest URL and click **Install** → **Allow**:
   ```text
   https://penpot.local/fig-importer/manifest.json
   ```
3. Launch **Figma Importer** (the panel automatically syncs with Penpot's light/dark theme).
4. Drop your `.fig` file (or click **Choose file**), pick the target team/project, optionally edit the document name or toggle token bindings, and click **Import to Penpot**.
5. Review the conversion report (converted/approximated/skipped counts and warnings) and click **Open in Penpot** to open the imported file immediately.

### Option 2: Standalone Browser Tab

While signed in to `https://penpot.local`, visit **`https://penpot.local/fig-importer/`** in your browser. From there you can either:
* **Import to Penpot** — converts and imports the `.fig` file directly into your chosen project.
* **Check compatibility** — runs a dry-run conversion (`POST /fig-importer/api/convert`) to inspect counts and warnings without creating a Penpot file.

### How `fig-importer` Works

1. **Same-Origin Reverse Proxy ([`Caddyfile`](Caddyfile)):** Caddy routes `/fig-importer*` to `fig-importer:3030` and all other traffic to `penpot-frontend:8080`. Sharing `https://penpot.local` lets the plugin UI forward your Penpot `auth-token` session cookie automatically.
2. **In-Memory Conversion ([`fig-importer/src/main.rs`](fig-importer/src/main.rs)):** Reads `.fig` bytes (`fig-reader`), translates layers, styles, components, and variables (`conversion-core`), builds and validates a `.penpot` v3 ZIP (`penpot-writer`), and collects a `conversion-report`.
3. **Direct Backend RPC ([`fig-importer/src/penpot.rs`](fig-importer/src/penpot.rs)):** Connects to `http://penpot-backend:6060` over the internal `penpot` Docker network to list editable projects (`get-teams` + `get-projects`) and upload `.penpot` archives to `import-binfile`, parsing Penpot's Transit SSE stream for the created `fileId`.

### `fig-importer` Endpoints & Developer Reference

| Method & Path | Purpose |
| :--- | :--- |
| `GET /fig-importer/` | Serves the interactive importer UI |
| `GET /fig-importer/manifest.json` | Penpot Plugin v2 manifest (`plugin.js` + `icon.svg`) |
| `GET /fig-importer/health` | Service liveness check (`{"status":"ok"}`) |
| `GET /fig-importer/api/projects` | Lists editable Penpot projects for the signed-in session |
| `POST /fig-importer/api/convert` | Dry-run `.fig` conversion & report (no Penpot write) |
| `POST /fig-importer/api/import` | Converts `.fig` and imports `.penpot` v3 into `projectId` |

* **Upload Limit:** `512 MiB` per `.fig` upload.
* **Environment Variables:** `PENPOT_BACKEND_URL` (defaults to `http://penpot-backend:6060`).
* **Run Rust Unit Tests** (inside `wsl -d penpot`):
  ```bash
  docker run --rm -v /mnt/g/penpot/fig-importer:/src:ro -w /tmp rust:1-trixie \
    bash -c 'cp -r /src /tmp/build && cd /tmp/build && cargo test'
  ```

---

## First-Time Setup (Windows 11 + WSL2)

Follow these steps once when provisioning a fresh Windows machine.

### Step 1: Update WSL & Install an Isolated Linux Distro (PowerShell)

1. Update WSL to the latest release:
   ```powershell
   wsl --update
   ```
2. Install **Ubuntu 26.04 LTS** under a dedicated distro name (`penpot`) so any existing WSL distribution stays isolated:
   ```powershell
   wsl --install Ubuntu-26.04 --name penpot
   ```
   When prompted, create a Unix username and password (used for `sudo`).
3. *(Optional)* Restore your preferred default WSL distro:
   ```powershell
   wsl --list --verbose
   wsl --set-default Debian
   ```

### Step 2: Update Ubuntu, Install Tools, & Verify `systemd` (inside `penpot` WSL)

Enter the new distro (`wsl -d penpot`):

1. Upgrade OS packages and install prerequisites (`util-linux-extra` provides `newgrp` on minimal Ubuntu images):
   ```bash
   sudo apt update && sudo apt full-upgrade -y
   sudo apt install -y ca-certificates curl util-linux-extra
   ```
2. Confirm `systemd` is PID 1 (required for `dockerd`):
   ```bash
   ps -p 1 -o comm=
   cat /etc/wsl.conf
   ```
   You should see `systemd` and `[boot]` → `systemd=true`. If not, add them to `/etc/wsl.conf`, exit WSL, run `wsl --terminate penpot` in PowerShell, and re-enter with `wsl -d penpot`.

### Step 3: Install Docker Engine + Compose Plugin (Ubuntu 26.04 `resolute`)

1. Remove any conflicting distro container packages (if present):
   ```bash
   dpkg --get-selections docker.io docker-compose docker-compose-v2 docker-doc docker-buildx podman-docker containerd runc 2>/dev/null | cut -f1 | xargs -r sudo apt remove -y
   ```
2. Add Docker's official GPG key:
   ```bash
   sudo install -m 0755 -d /etc/apt/keyrings
   sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
   sudo chmod a+r /etc/apt/keyrings/docker.asc
   ```
3. Add Docker's official repository using the DEB822 `.sources` format:
   ```bash
   CODENAME=$(. /etc/os-release && echo "${UBUNTU_CODENAME:-$VERSION_CODENAME}")
   ARCH=$(dpkg --print-architecture)
   sudo tee /etc/apt/sources.list.d/docker.sources > /dev/null <<EOF
   Types: deb
   URIs: https://download.docker.com/linux/ubuntu
   Suites: $CODENAME
   Components: stable
   Architectures: $ARCH
   Signed-By: /etc/apt/keyrings/docker.asc
   EOF
   ```
4. Verify `/etc/apt/sources.list.d/docker.sources` has literal `Suites:` and `Architectures:` values, then install Docker Engine + Compose:
   ```bash
   sudo apt update
   sudo apt install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
   ```
5. Allow running `docker` without `sudo` and verify versions:
   ```bash
   sudo usermod -aG docker $USER
   newgrp docker
   docker version
   docker compose version
   ```

### Step 4: Configure Compose & Environment

This repository already provides [`docker-compose.yaml`](docker-compose.yaml), [`docker-compose.override.yaml`](docker-compose.override.yaml), [`Caddyfile`](Caddyfile), and [`fig-importer/`](fig-importer/). Before starting on a new machine:

1. Generate a unique secret key and set it in `x-secret-key` (`PENPOT_SECRET_KEY`) inside [`docker-compose.yaml`](docker-compose.yaml):
   ```bash
   python3 -c "import secrets; print(secrets.token_urlsafe(64))"
   ```
2. Confirm the key settings already configured in [`docker-compose.yaml`](docker-compose.yaml):
   * `PENPOT_PUBLIC_URI: https://penpot.local`
   * `PENPOT_FLAGS: disable-email-verification enable-smtp enable-prepl-server enable-feature-render-wasm enable-render-switch enable-mcp` (removes `disable-secure-session-cookies` for HTTPS and enables WASM rendering + renderer switch)
   * Direct `9001:8080` port mapping commented out on `penpot-frontend` so all traffic enters through Caddy over HTTPS
3. Confirm Docker Compose merges the base file and override cleanly:
   ```bash
   cd /mnt/g/penpot
   docker compose -p penpot config --services
   ```

### Step 5: Start Stack, Map Domain, & Trust Caddy's Root Certificate

1. Build and start all services (from `/mnt/g/penpot` inside `wsl -d penpot`):
   ```bash
   docker compose -p penpot up -d --build
   docker compose -p penpot ps
   ```
2. Export Caddy's generated local root CA certificate:
   ```bash
   docker compose -p penpot cp caddy:/data/caddy/pki/authorities/local/root.crt ./caddy-root.crt
   ```
3. In **Windows PowerShell (Run as Administrator)**, add `penpot.local` to `hosts` and trust the certificate in the Windows Root store:
   ```powershell
   Add-Content -Path "$env:SystemRoot\System32\drivers\etc\hosts" -Value "`n127.0.0.1 penpot.local"
   certutil -addstore -f "ROOT" "G:\penpot\caddy-root.crt"
   ```

### Step 6: Account Creation, Mailpit, WASM Renderer, & Browser Notes

* **Open Penpot:** Visit `https://penpot.local` in Chrome or Edge and verify the trusted HTTPS padlock.
* **Register with a Local Email:** Click **Create an account** and enter any local address (for example `you@penpot.local`). You do not need to create a mailbox anywhere: `penpot-backend` sends outgoing mail to the **`penpot-mailpit`** container (`penpot-mailpit:1025`), which catches every message at **`http://localhost:8025`**, and `disable-email-verification` lets you sign in immediately.
* **Browser Extension Conflict (Blank White Page):** Penpot's plugin runtime uses SES (`Secure ECMAScript`) lockdown. Extensions that aggressively patch DOM prototypes or globals (such as **QuillBot** or similar writing assistants) can cause a white page on load. Open `chrome://extensions` (or `edge://extensions`), open **Details** on the conflicting extension, restrict **Site access** so it does not run automatically on `penpot.local`, and hard-reload (`Ctrl+Shift+R`).
* **Enable WASM Rendering:** Inside a workspace, enable the WASM renderer under **Settings → General** (exposed by `enable-render-switch`), or append `&wasm=true` to a workspace URL.
* **Install as a Desktop PWA:** Use the **Install App** icon in Chrome/Edge's address bar to run Penpot in its own standalone app window.

---

## Moving to a Cloud Server

1. Point your domain's DNS `A` record (e.g., `penpot.yourdomain.com`) to your server IP.
2. In [`Caddyfile`](Caddyfile), replace `penpot.local` with `penpot.yourdomain.com` and **remove `tls internal`** so Caddy obtains and renews Let's Encrypt certificates automatically.
3. In [`docker-compose.yaml`](docker-compose.yaml):
   * Set `PENPOT_PUBLIC_URI` to `https://penpot.yourdomain.com`.
   * Replace `penpot-mailpit` SMTP settings with a real SMTP provider, remove `disable-email-verification`, and optionally add `disable-registration` once your accounts exist.
4. Recreate containers so the frontend picks up the new public URI:
   ```bash
   docker compose -p penpot up -d --force-recreate
   ```
