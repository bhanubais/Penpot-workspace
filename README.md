# Penpot Self-Hosted Workspace

Self-hosted Penpot setup running on **WSL2 (Ubuntu 26.04)** with **Docker Engine + Compose**, a **Caddy HTTPS reverse proxy**, **WASM/WebGL rendering (`render-wasm`)**, and **Desktop PWA** support.

---

## Setup

### Step 1: Update WSL & Install an Isolated Linux Distro (PowerShell)

1. Update WSL to the latest release:
```powershell
wsl --update
```

2. Install **Ubuntu 26.04 LTS** under a dedicated name (`penpot`) so any existing WSL distribution (such as `Debian`) stays untouched:
```powershell
wsl --install Ubuntu-26.04 --name penpot
```
When it launches, create a Unix **username** and **password** (used for `sudo`).

3. *(Optional)* Keep your original distro as the default WSL distro:
```powershell
wsl --list --verbose
wsl --set-default Debian
```

---

### Step 2: Update Ubuntu, Bash Tools, and Verify `systemd` (inside `penpot` WSL)

Open your `penpot` distro:
```powershell
wsl -d penpot
```

1. Update package lists, upgrade all OS/bash tools, and install prerequisites (`util-linux-extra` provides `newgrp` on minimal Ubuntu images):
```bash
sudo apt update && sudo apt full-upgrade -y
sudo apt install -y ca-certificates curl util-linux-extra
```

2. Verify `systemd` is PID 1 (required so `dockerd` runs as a service):
```bash
ps -p 1 -o comm=
cat /etc/wsl.conf
```
You should see `systemd` and `[boot]` -> `systemd=true`.  
*(If not, add `[boot]` and `systemd=true` to `/etc/wsl.conf`, exit WSL, run `wsl --terminate penpot` in PowerShell, and re-enter with `wsl -d penpot`.)*

---

### Step 3: Install Docker Engine + Compose Plugin (Ubuntu 26.04 `resolute`)

1. Remove any conflicting unofficial/distro container packages (if present):
```bash
dpkg --get-selections docker.io docker-compose docker-compose-v2 docker-doc docker-buildx podman-docker containerd runc 2>/dev/null | cut -f1 | xargs -r sudo apt remove -y
```

2. Download Docker's official GPG signing key and make it readable by `apt`:
```bash
sudo install -m 0755 -d /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
```

3. Add Docker's official repository using the modern DEB822 `.sources` format (resolve variables first so `apt` sees literal values):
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

4. Verify `/etc/apt/sources.list.d/docker.sources` contains literal values (e.g., `Suites: resolute` and `Architectures: amd64`):
```bash
cat /etc/apt/sources.list.d/docker.sources
```

5. Install Docker Engine, containerd, Buildx, and Docker Compose:
```bash
sudo apt update
sudo apt install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin
```

6. Allow running `docker` without `sudo` and verify versions:
```bash
sudo usermod -aG docker $USER
newgrp docker
docker version
docker compose version
```

---

### Step 4: Download & Configure Penpot (`docker-compose.yaml`)

1. Create/enter your project folder (`G:\penpot` -> `/mnt/g/penpot`) and download Penpot's official Compose file:
```bash
mkdir -p /mnt/g/penpot
cd /mnt/g/penpot
curl -o docker-compose.yaml https://raw.githubusercontent.com/penpot/penpot/main/docker/images/docker-compose.yaml
```

2. Generate a random `PENPOT_SECRET_KEY`:
```bash
python3 -c "import secrets; print(secrets.token_urlsafe(64))"
```

3. Edit `docker-compose.yaml`:
   * **Secret key (`x-secret-key`):** Replace `change-this-insecure-key` with the generated key above.
   * **Public URI (`x-uri`):** Change `http://localhost:9001` to:
     ```yaml
     PENPOT_PUBLIC_URI: https://penpot.local
     ```
   * **Feature flags (`x-flags`):** Keep the existing defaults, remove `disable-secure-session-cookies` (since we serve over HTTPS), and add the WASM renderer flags:
     ```yaml
     PENPOT_FLAGS: disable-email-verification enable-smtp enable-prepl-server enable-feature-render-wasm enable-render-switch enable-mcp
     ```
     * `enable-feature-render-wasm`: enables the Rust/Skia WebGL/WASM canvas renderer.
     * `enable-render-switch`: exposes the SVG / WASM toggle under **Settings > General** (note: defaults per user to SVG until toggled, or use `&wasm=true` in the URL).
   * **Hide direct HTTP port (`penpot-frontend`):** Comment out `9001:8080` so all traffic enters through Caddy over HTTPS:
     ```yaml
     # ports:
     #   - 9001:8080
     ```

---

### Step 5: Add Caddy Reverse Proxy (`Caddyfile` + `docker-compose.override.yaml`)

Run inside `/mnt/g/penpot` in WSL (ensures clean Linux `LF` line endings):

1. Create `Caddyfile`:
```bash
cat <<'EOF' > /mnt/g/penpot/Caddyfile
penpot.local {
    tls internal
    encode zstd gzip
    reverse_proxy penpot-frontend:8080
}
EOF
```

2. Create `docker-compose.override.yaml`:
```bash
cat <<'EOF' > /mnt/g/penpot/docker-compose.override.yaml
volumes:
  caddy_data:
  caddy_config:

services:
  caddy:
    image: caddy:2-alpine
    restart: always
    depends_on:
      - penpot-frontend
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile:ro
      - caddy_data:/data
      - caddy_config:/config
    networks:
      - penpot
EOF
```

3. Verify Docker Compose merges both files cleanly:
```bash
docker compose -p penpot config --services
```

---

### Step 6: Start Penpot, Map Local Domain, & Trust HTTPS Certificate

1. Pull images and start all containers (inside `penpot` WSL in `/mnt/g/penpot`):
```bash
docker compose -p penpot up -d
```

2. Monitor startup and wait until containers are healthy:
```bash
docker compose -p penpot ps
docker compose -p penpot logs -f penpot-backend penpot-frontend caddy
```
*(Press `Ctrl+C` to exit `logs -f`.)*

3. Export Caddy's local root CA certificate:
```bash
docker compose -p penpot cp caddy:/data/caddy/pki/authorities/local/root.crt ./caddy-root.crt
```

4. In **Windows PowerShell (Run as Administrator)**, map `penpot.local` and trust Caddy's local root certificate:
```powershell
Add-Content -Path "$env:SystemRoot\System32\drivers\etc\hosts" -Value "`n127.0.0.1 penpot.local"
certutil -addstore -f "ROOT" "G:\penpot\caddy-root.crt"
```

---

### Step 7: Registration, Local Email (Mailpit), Browser Notes, & PWA

1. **Open Penpot:** Visit **`https://penpot.local`** in Chrome or Edge and confirm there is a trusted HTTPS padlock (no certificate warning).
2. **Browser Extension Conflict Note:** Penpot's plugin runtime uses SES (`Secure ECMAScript`) lockdown. Aggressive DOM/prototype-injecting extensions (such as **QuillBot** or similar writing/AI assistants) can crash Penpot into a blank white page during startup. If you see a white screen, open `chrome://extensions`, click **Details** on the conflicting extension, and restrict **Site access** from *"On all sites"* to *"On specific sites"* / *"On click"* (excluding `penpot.local`), then hard-reload (`Ctrl+Shift+R`).
3. **Register Using a Local Email (No Real Mailbox Needed):**
   * Click **Create an account** and enter any made-up local email such as `bhanu@penpot.local` or `admin@penpot.local`.
   * You do **not** need to create a mailbox anywhere first: `penpot-backend` routes all outgoing mail to the local **`penpot-mailpit`** container (`penpot-mailpit:1025`), which acts as a catch-all inbox.
   * Because `disable-email-verification` is set in `PENPOT_FLAGS`, you can sign in immediately without verifying your email.
   * Whenever you test **Forgot password?** or **team invitations**, open **`http://localhost:8025`** to view every captured email in the Mailpit web UI.
4. **Enable the WASM Renderer:**
   * Open a design file and enable the WASM renderer under **Settings > General** (when `enable-render-switch` is enabled), or append `&wasm=true` to the workspace URL.
5. **Install as a Desktop PWA:**
   * Click the **Install App** icon in Chrome/Edge's address bar to run Penpot in its own standalone window.

---

### Daily Controls & Moving to the Cloud

#### Daily WSL / Docker Controls
* **Start Penpot (keep terminal open while using `https://penpot.local`):**
  > Why: Windows automatically suspends a WSL2 distro ~8 seconds after its last active `wsl.exe` session exits, which stops Docker and Penpot if you run `up -d` in a one-shot `wsl -d penpot -- bash -c ...` command. Keeping an open session prevents WSL from shutting down.
  ```powershell
  wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot up -d && echo 'Penpot running at https://penpot.local (keep this window open)' && exec sleep infinity"
  ```
* **Or start Penpot detached in the background (no terminal window needed):**
  ```powershell
  Start-Process -WindowStyle Hidden wsl.exe -ArgumentList '-d', 'penpot', '--', 'bash', '-c', 'cd /mnt/g/penpot && docker compose -p penpot up -d && exec sleep infinity'
  ```
* **Stop containers cleanly:** `wsl -d penpot -- bash -c "cd /mnt/g/penpot && docker compose -p penpot down"`
* **Free all WSL2 RAM when done:** `wsl -t penpot` (PowerShell)

#### Moving to a Cloud Server
1. Point your domain's DNS `A` record (e.g., `penpot.yourdomain.com`) to your server IP.
2. In `Caddyfile`, replace `penpot.local` with `penpot.yourdomain.com` and **remove `tls internal`** so Caddy fetches and renews real Let's Encrypt certificates automatically.
3. In `docker-compose.yaml`:
   * Update `PENPOT_PUBLIC_URI` to `https://penpot.yourdomain.com`.
   * Replace `penpot-mailpit` SMTP settings with a real SMTP provider and remove `disable-email-verification` (and optionally add `disable-registration` once your accounts exist).
4. Recreate containers so the frontend picks up the new public URI:
   ```bash
   docker compose -p penpot up -d --force-recreate
   ```


---

## Built-in Figma (`.fig`) Importer

This stack includes **`fig-importer`**, an internal Rust sidecar built on [Figma2Penpot](https://github.com/danialshirali16/Figma2Penpot) that converts local Figma archives (`.fig`) directly into `.penpot` v3 files and imports them into your self-hosted Penpot instance—without leaving `https://penpot.local` or configuring external API tokens.

### How It Works

1. **Same-Origin Reverse Proxy ([`Caddyfile`](Caddyfile)):** Caddy routes `/fig-importer*` to the `fig-importer` container (`port 3030`) and everything else to `penpot-frontend`. Because both live under `https://penpot.local`, your active Penpot `auth-token` session cookie works automatically.
2. **In-Memory Conversion ([`fig-importer/src/main.rs`](fig-importer/src/main.rs)):** `fig-importer` parses the uploaded `.fig` binary (`fig-reader`), translates pages, layers, styles, components, and variables (`conversion-core`), builds and validates a `.penpot` v3 ZIP archive (`penpot-writer`), and generates a diagnostic `conversion-report`.
3. **Direct Backend Import ([`fig-importer/src/penpot.rs`](fig-importer/src/penpot.rs)):** Over the internal `penpot` Docker network (`http://penpot-backend:6060`), `fig-importer` lists your editable projects (`get-teams` / `get-projects`) and streams the validated `.penpot` archive to Penpot's `import-binfile` SSE endpoint, returning the new `fileId` and conversion report.

---

### Usage

First, export your design from Figma via **File -> Save local copy…** to get a `.fig` file.

#### Option 1: Directly Inside the Penpot Editor (Recommended)

1. Open any file in `https://penpot.local` and open **Plugins** (`Ctrl+Alt+P` or the Plugins menu).
2. Enter the local plugin manifest URL and install it:
   ```text
   https://penpot.local/fig-importer/manifest.json
   ```
3. Launch **Figma Importer** (the modal automatically matches Penpot's light/dark theme).
4. Drop your `.fig` file, pick the target team/project, optionally customize the document name or token-binding option, and click **Import to Penpot**.
5. Review the conversion metrics/warnings and click **Open in Penpot** to open the imported file immediately.

#### Option 2: Standalone Browser Page

While signed in to `https://penpot.local`, visit **`https://penpot.local/fig-importer/`** in any browser tab. You can either:
* **Import to Penpot:** Converts the `.fig` file and creates the document in your selected project.
* **Check Compatibility:** Runs a dry-run conversion (`/fig-importer/api/convert`) to inspect layer counts and unsupported/warning notes without creating a file.

---

### `fig-importer` Endpoints & Limits

| Method & Path | Purpose |
| :--- | :--- |
| `GET /fig-importer/` | Serves the interactive importer UI |
| `GET /fig-importer/manifest.json` | Penpot Plugin v2 manifest (`plugin.js` + `icon.svg`) |
| `GET /fig-importer/health` | Service liveness check (`{"status":"ok"}`) |
| `GET /fig-importer/api/projects` | Lists editable Penpot projects for the signed-in session |
| `POST /fig-importer/api/convert` | Dry-run `.fig` conversion & compatibility report (no Penpot write) |
| `POST /fig-importer/api/import` | Converts `.fig` and imports `.penpot` v3 into the selected `projectId` |

* **Max Upload Size:** `512 MiB` per `.fig` upload.
* **Environment Variables:** `PENPOT_BACKEND_URL` (defaults to `http://penpot-backend:6060` inside Docker Compose).
* **Rebuild / Update Sidecar:**
  ```bash
  docker compose -p penpot up -d --build fig-importer
  ```
* **Run `fig-importer` Unit Tests:**
  ```bash
  docker run --rm -v /mnt/g/penpot/fig-importer:/src:ro -w /tmp rust:1-trixie \
    bash -c 'cp -r /src /tmp/build && cd /tmp/build && cargo test'
  ```
