<div align="center">

# S3MANAGER

**Cross-platform desktop file manager for all S3-compatible storage services**

[![License: AGPL v3+](https://img.shields.io/badge/License-AGPL--3.0--or--later-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/bahadirdogru/S3MANAGER?label=release)](https://github.com/bahadirdogru/S3MANAGER/releases)
[![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)](https://tauri.app/)
[![Rust](https://img.shields.io/badge/Rust-backend-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![SvelteKit](https://img.shields.io/badge/SvelteKit-TypeScript-FF3E00?logo=svelte&logoColor=white)](https://svelte.dev/)
[![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%7C%20macOS-lightgrey)](https://github.com/bahadirdogru/S3MANAGER/releases)
[![Website](https://img.shields.io/badge/Website-s3manager.bahadirdogru.com-00A884)](https://s3manager.bahadirdogru.com/)

[Features](#features) · [Installation](#installation) · [Website](https://s3manager.bahadirdogru.com/) · [Roadmap](#roadmap) · [Usage](#usage) · [Development](#development) · [Documentation](#documentation)

</div>

---

> **Doc Map** — Project documentation guide
>
> | File | What to read it for |
> |------|---------------------|
> | [README.md](README.md) | Installation, usage, project overview (English — GitHub/GitLab homepage) |
> | [readmetr.md](readmetr.md) | Kurulum, kullanım, proje tanıtımı (Türkçe) |
> | [docs/](docs/) | Marketing website ([s3manager.bahadirdogru.com](https://s3manager.bahadirdogru.com/)) |
> | [UI.md](UI.md) | Colors, theme tokens, shadcn-svelte component and UX rules |
> | [ARCHITECTURE.md](ARCHITECTURE.md) | Architecture layers, data flow, concurrency (human-readable) |
> | [LLM.md](LLM.md) | Current code structure, file map, development constraints (LLM) |
> | [PROCESS.md](process.md) | Chronological change log (changelog) |
>
> Turkish version: [readmetr.md](readmetr.md)

## About

**S3MANAGER** lets you manage files on any S3-compatible storage service — AWS S3, DigitalOcean Spaces, MinIO, Cloudflare R2 and others — with a native desktop experience. Upload, download, sharing and folder management come together in a single modern interface.

Since v1.0.0 the app is built with **Tauri 2**: a **Rust** backend (`aws-sdk-s3`, `tokio`) and a **SvelteKit + TypeScript** frontend using **shadcn-svelte** components. The earlier PySide6 (Python) version is available in releases up to v0.0.9.

This project is developed by [Bahadır Doğru](https://bahadirdogru.com) under the name **S3MANAGER** and is released as open source under the **AGPL-3.0-or-later** license.

## Features

<table>
<tr>
<td width="50%" valign="top">

### 📁 File Explorer
- Breadcrumb navigation, back history
- Paginated lazy loading (infinite scroll) with a virtualised list, smooth with tens of thousands of files
- Column sorting, Ctrl/Shift multi-select
- Copy / move / rename (F2, Ctrl+C/X)
- Server-side prefix search
- Right-panel preview (images, text)
- Object version history, download any version
- Lazy ACL badges for visible rows

### ⬆️ Upload
- File and folder upload
- Drag-and-drop onto the main window
- Private / Public ACL
- Optional server-side encryption (SSE-S3, SSE-KMS, SSE-C)
- Automatic Content-Type, Content-Disposition, Cache-Control
- Multipart (>16 MB) with per-part progress
- Parallel uploads (max 3); cancel aborts the multipart upload

</td>
<td width="50%" valign="top">

### ⬇️ Download & Share
- Single / multi-file and folder download
- Download a selection as one ZIP archive
- Export a folder’s file list as a text file
- Written to `.part`, renamed when complete
- 3- or 7-day presigned URLs, copied to clipboard
- Public URL for public-read objects, with an optional CDN / custom-domain template

### 🔌 Connections & Buckets
- Multiple saved profiles, quick switching
- Access keys, AWS credential chain (IAM) or anonymous access
- List, create, delete and open buckets
- View and edit bucket policies

### 🎨 Modern UI
- Tauri 2 + SvelteKit + shadcn-svelte
- WhatsApp-inspired dark/light theme
- Transfer panel with speed and progress
- Toast notifications, keyboard shortcuts
- Signed in-app updates
- Details: [UI.md](UI.md)

</td>
</tr>
</table>

### Screenshot

![S3MANAGER main window](docs/screenshots/main-dark.png)

More screenshots: [marketing site](https://s3manager.bahadirdogru.com/#ekran-goruntuleri)

## Installation

### Binary (end user)

Download the file for your platform from [Releases](https://github.com/bahadirdogru/S3MANAGER/releases):

| Platform | File |
|----------|------|
| Windows | `S3MANAGER_<version>_x64-setup.exe` (NSIS) or `S3MANAGER_<version>_x64_tr-TR.msi` |
| macOS (Apple Silicon) | `S3MANAGER_<version>_aarch64.dmg` |
| macOS (Intel) | `S3MANAGER_<version>_x64.dmg` |
| Linux x86_64 | `.AppImage`, `.deb` or `.rpm` |
| Linux ARM64 | `.AppImage`, `.deb` or `.rpm` (`aarch64` / `arm64`) |

Minimum macOS is **10.15 Catalina** (Tauri/WKWebView). Linux needs WebKitGTK 4.1 (preinstalled on current GNOME/KDE distributions).

> **Note:** Binaries are not code-signed; Windows SmartScreen / macOS Gatekeeper may show warnings.

### Updates

The app checks for a new release on launch (and from **Settings → About**). **Update** downloads the package, verifies its signature, installs it and restarts the app; running transfers are cancelled only after you confirm. This works for installs from v1.1.0 on; earlier versions need one manual download. On Linux, `.deb` and `.rpm` installs ask for the administrator password. Builds from source only link to the release page.

### From source

Requirements: [Rust](https://rustup.rs/) (stable), Node.js 22+, pnpm, and the [Tauri system prerequisites](https://tauri.app/start/prerequisites/) (on Fedora: `webkit2gtk4.1-devel gtk3-devel libsoup3-devel openssl-devel`).

```bash
git clone https://github.com/bahadirdogru/S3MANAGER.git
cd S3MANAGER
pnpm install
pnpm tauri dev
```

On first run enter your region/endpoint, bucket and credentials. Credentials are saved to `~/.s3manager/config.ini` — the same file the Python version used, so existing settings keep working.

## Usage

### Connection

1. Choose **DigitalOcean Spaces** (pick a region) or **Other S3-compatible** (endpoint, region, optional path-style addressing for MinIO and similar)
2. Enter the bucket and choose how to authenticate:
   - **Access key pair**
   - **AWS credential chain** — environment, `~/.aws`, SSO, instance or container role. The identity is sent to the endpoint you enter, so use it only with endpoints you trust
   - **Anonymous** — unsigned requests for public buckets; the region must match the bucket's
3. **Connect** (validated with `HeadBucket`, or a one-item listing when anonymous)
4. The last used connection opens automatically on launch

### Profiles

Remembered connections are saved as profiles (named after the bucket unless you choose a name). Click the bucket name in the toolbar to switch; running transfers continue on the connection they started on. Delete profiles in **Settings → Connection**.

### Advanced connection options

| Option | Effect |
|--------|--------|
| Encryption | Applied to everything the app uploads, copies or rewrites: bucket default, SSE-S3, SSE-KMS (optional key id) or SSE-C (your own 32-byte key, as 32 characters or base64; https only) |
| Public link template | For a CDN or custom domain, e.g. `https://cdn.example.com/{key}`. `{key}` is required, `{bucket}` optional |

With SSE-C, losing the key means losing the files, and share links cannot be created for encrypted objects. Secrets, including the SSE-C key, are stored as plain text in `config.ini`.

### Buckets

Toolbar bucket name → **Buckets…**: open a bucket (or type the name of one you cannot list), create one, delete an empty one, or edit its policy. Opening a bucket does not change saved profiles. Keys limited to a single bucket cannot list buckets.

### File explorer

- Double-click (or Enter) a folder to open it; navigate with breadcrumbs, **Back** (Backspace / Alt+←), **Refresh** (F5)
- Click column headers to sort; Ctrl/Shift-click to multi-select; right-click for the context menu
- Search box filters the current folder by name prefix on the server

### Upload

1. **Upload File** / **Upload Folder**, or drag files onto the window
2. Review the list (files that will be overwritten are marked), choose Private/Public → **Start upload**
3. Progress, speed and status appear in the bottom transfer panel; each transfer can be cancelled

Content-Type and Content-Disposition are set from the file extension (e.g. `.html` opens in the browser, `.zip` downloads). Rules are edited in **Settings → Metadata** (`[upload_metadata]` in `config.ini`).

### Download

Select files/folders → **Download** → choose a destination folder. Folders are downloaded recursively. Finished downloads have a **Show in folder** button.

Right-click → **Download as ZIP…** packs the selection into a single archive.

**File list:** right-click a folder → **Dosya listesini indir (.txt)** (download file list), or use the button at the right end of the path bar for the open folder. The text file holds every file in the folder and its subfolders, one relative path per line.

### Versions

Right-click a file → **Versions…** lists its history (on buckets with versioning) and downloads any version. Files whose latest version is a delete marker do not appear in the file list.

### Share

Right-click a file → **Share (3 days)** / **Share (7 days)**. The presigned link is copied to the clipboard automatically. Anonymous connections copy the public address instead.

### Object properties

Right-click → **Properties** (or Enter / double-click on a file): edit Content-Type, Cache-Control, Content-Disposition, custom metadata (`x-amz-meta-*`) and ACL. Public objects show their public URL.

### Settings

| Tab | Function |
|-----|----------|
| Connection | Current connection; saved profiles; new connection |
| Metadata | Content-Type / Disposition / Cache-Control rules |
| Appearance | Dark / light theme |
| Log | Last lines of `~/.s3manager/app.log` |
| Maintenance | List / abort incomplete multipart uploads |
| About | Version, update check and install, links |

### Keyboard shortcuts

| Key | Action |
|-----|--------|
| F5 / Ctrl+R | Refresh |
| Del | Delete selected |
| F2 | Rename |
| Ctrl+A / Esc | Select all / clear selection |
| Ctrl+C / Ctrl+X | Copy / move selected to a folder |
| Ctrl+U | Upload files |
| Ctrl+Shift+N | New folder |
| Ctrl+F | Focus search |
| Enter | Open folder / file properties |
| Backspace, Alt+← | Back |

## Roadmap

Contributions and suggestions are welcome via [Issues](https://github.com/bahadirdogru/S3MANAGER/issues).

### Near term — core S3 operations

| Feature | Description | Status |
|---------|-------------|--------|
| **Credential security** | OS keyring instead of plain-text `config.ini` | Planned |
| **Presigned upload URL** | `PutObject` presigned sharing | Planned |

### Mid term — productivity and management

| Feature | Description | Status |
|---------|-------------|--------|
| **Upload resume** | Resume interrupted multipart uploads | Planned |
| **Bucket settings** | CORS, lifecycle, versioning, website | Planned |
| **Object tagging** | `Get/PutObjectTagging` — DO compatibility needs testing | Planned |
| **Large-object copy** | `UploadPartCopy` for objects > 5 GB | Planned |

### DigitalOcean Platform API

Requires a separate **DO API token** (Spaces keys do not work).

| Feature | API | Status |
|---------|-----|--------|
| **CDN cache purge** | `DELETE /v2/cdn/endpoints/{id}/cache` | Planned |
| CDN endpoint list / TTL / custom domain | `/v2/cdn/endpoints` | Planned |

### Completed

- **v1.1.0** — Connection profiles, bucket management and policy editor, ZIP download, file list export, version history, anonymous and IAM authentication, server-side encryption, public link template, virtualised file list, signed auto-updates
- **v1.0.0** — Rewrite in Tauri 2 (Rust + SvelteKit/TypeScript + shadcn-svelte); any S3-compatible endpoint; ACL preserved on copy/move/metadata edits; public URL display; cancel aborts multipart uploads
- **v0.0.7+** — Object properties, incomplete multipart management, bulk delete, rename/move/copy, prefix search, drag-and-drop, transfer history, preview panel

### Deliberately out of scope (for now)

- Full IAM/STS management console
- Glacier / deep archive storage class transitions
- KMS key management

## Development

```bash
pnpm tauri dev      # app with Vite HMR
pnpm check          # svelte-check (TypeScript + Svelte)
pnpm test:rust      # Rust unit tests
pnpm tauri build    # release bundles for the current platform
```

### Tests against a live endpoint

`pnpm test:live` runs the ignored integration tests (listing, paging, copy/rename/delete, metadata, presign, multipart upload, folder download, cancel). Each run uses a fresh `it-<uuid>/` prefix and deletes it afterwards. Locally with MinIO:

```bash
podman run -d --rm --name s3m-minio -p 9000:9000 \
  -e MINIO_ROOT_USER=minioadmin -e MINIO_ROOT_PASSWORD=minioadmin \
  cgr.dev/chainguard/minio:latest server /data
curl --aws-sigv4 "aws:amz:us-east-1:s3" --user minioadmin:minioadmin -X PUT http://localhost:9000/s3m-test

S3M_IT_ENDPOINT=http://localhost:9000 S3M_IT_KEY=minioadmin S3M_IT_SECRET=minioadmin \
S3M_IT_BUCKET=s3m-test S3M_IT_PATH_STYLE=1 pnpm test:live
```

SSE tests are skipped unless the endpoint supports them: set `S3M_IT_KMS_KEY` for SSE-S3/KMS (MinIO: start it with `MINIO_KMS_SECRET_KEY=<name>:<base64 of 32 bytes>` and pass `<name>`); SSE-C runs when the endpoint is `https` (trust a local CA with `SSL_CERT_FILE`). The credential-chain test needs `AWS_ACCESS_KEY_ID` / `AWS_SECRET_ACCESS_KEY` of the test endpoint.

MinIO ignores canned ACLs; on Spaces or AWS also set `S3M_IT_ACL=1` to assert them. CI runs the same tests against MinIO before the build matrix.

### Release

Set the same version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, add `release-notes/vX.Y.Z.md`, commit, then (once the release is published, set `version` in `docs/_config.yml` so the website shows it):

```bash
git tag v1.1.0
git push origin main v1.1.0
```

The `Release` workflow creates a draft release from the notes file, builds and signs Windows, macOS (arm64 + x86_64) and Linux (x86_64 + arm64) bundles with `tauri-action`, checks that `latest.json` (the updater manifest) lists every platform, and only then publishes. If that check fails the release stays a draft.

Signing needs the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; the matching public key is in `src-tauri/tauri.conf.json`. **Keep a backup of the private key and password.** Installed apps accept only updates signed with it, so losing it means every user has to reinstall by hand. Local and CI builds do not need the key.

## Logging and configuration

- Log: `~/.s3manager/app.log` (rotated at 2 MB)
- Config: `~/.s3manager/config.ini` — example: [config.example.ini](config.example.ini)

## Development note

**LLM (Large Language Model)** tools were used during the coding process for this project. Architecture decisions, code structure, and development constraints are documented in [LLM.md](LLM.md).

## Documentation

| File | Content |
|------|---------|
| [docs/](docs/) | Marketing site — [s3manager.bahadirdogru.com](https://s3manager.bahadirdogru.com/) |
| [process.md](process.md) | Change history (changelog) |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Architecture and data flow |
| [UI.md](UI.md) | Design system |
| [LLM.md](LLM.md) | LLM development guide |

---

<div align="center">

## Author & License

**S3MANAGER** — Copyright © 2026 [Bahadır Doğru](https://bahadirdogru.com)

This project is released as open source under the [GNU Affero General Public License v3.0 or later](LICENSE).

</div>
