<p align="center"><img src="docs/screenshots/banner.jpg" alt="Kae Mods – mod manager for Deadlock" width="100%"></p>

<h1 align="center">Kae Mods</h1>

<p align="center">A free, source-available mod manager for Valve's Deadlock.<br>Install mods in one click, keep them updated and find the one a game patch broke.</p>

<p align="center">
  <a href="https://github.com/TheGudwinn/kae-mods/releases/latest"><img src="https://img.shields.io/github/v/release/TheGudwinn/kae-mods?style=for-the-badge&label=release&color=1b1b1f" alt="Latest release"></a>
  <a href="https://github.com/TheGudwinn/kae-mods/releases"><img src="https://img.shields.io/github/downloads/TheGudwinn/kae-mods/total?style=for-the-badge&color=1b1b1f" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Strict%201.0.0-1b1b1f?style=for-the-badge" alt="PolyForm Strict 1.0.0"></a>
</p>

<p align="center">
  <b><a href="https://kaemods.cc/en/download/">Download</a></b> ·
  <a href="https://kaemods.cc">Website</a> ·
  <a href="https://kaemods.cc/en/news/how-to-install-deadlock-mods/">Install guide</a> ·
  <a href="https://github.com/TheGudwinn/kae-mods/issues">Report a bug</a> ·
  <a href="README.ru.md">Русский</a>
</p>

## Screenshots

| Catalog | Library |
|---|---|
| ![Mod catalog](docs/screenshots/catalog.jpg) | ![Mod library](docs/screenshots/library.jpg) |

| Hero skins in 3D | Builds |
|---|---|
| ![3D preview of hero skins](docs/screenshots/heroes.jpg) | ![Mod builds](docs/screenshots/builds.jpg) |

## What it does

**Mods**
- GameBanana catalog with search, categories and sorting. It is cached and opens without a connection
- One-click install of `.zip`, `.7z`, `.rar` and `.vpk`, with a queue you can pause
- Enable, disable, reorder and remove mods, undo the last action
- Updates one by one or all at once, including mods installed by other managers
- 3D preview of hero skins with ability animations

**After a game patch**
- A list of risky mods, switched off with one button and offered back when the author updates them
- A search for the broken mod by halves
- A camera check for hero models

**Sharing**
- Profiles with a one-line share code
- Player builds on [kaemods.cc](https://kaemods.cc/en/builds/)

**Restricted networks**
- HTTP, HTTPS and SOCKS5 proxies, mirrors and step-by-step diagnostics

## Installation

Windows 10 or 11 and Deadlock from Steam.

| Edition | What is inside | File in [Releases](https://github.com/TheGudwinn/kae-mods/releases/latest) |
|---|---|---|
| Deadlock | Only Deadlock | `Kae-Mods-Deadlock-…-installer.exe` |
| Full | Deadlock and a Minecraft section | `Kae-Mods-…-installer.exe` |

Portable versions are next to the installers. They run without installing and do not update themselves.

1. Run the installer. If SmartScreen warns you, choose **More info**, then **Run anyway**
2. Kae Mods finds the game through Steam, or set the path in Settings
3. Pick a mod in the catalog, press **Install**, then **Play**

## Safety and privacy

- No telemetry. Your library stays on your computer
- Mods are never executed: only resources are extracted from archives, with zip-slip protection and size limits
- `gameinfo.gi` is changed minimally and backed up first, every change is journaled
- No account is needed to install mods. Steam sign-in is only for builds, comments and likes

<details>
<summary><b>Which hosts the app talks to</b></summary>

| Host | Why |
|---|---|
| `gamebanana.com`, `images.gamebanana.com` | Catalog and downloads |
| `api.deadlock-api.com`, `assets-bucket.deadlock-api.com` | Heroes, pictures and statistics |
| `kaemods.cc` | Player builds, news, sign-in and sync if you turn it on |
| `github.com`, `raw.githubusercontent.com` | Updates (can be turned off), collections |
| Modrinth, CurseForge, Mojang, Microsoft, mod loader and Java servers | Minecraft section of the full edition only |

</details>

## Development

Node 24, pnpm, stable Rust and, on Windows, Visual Studio Build Tools with the C++ workload.

```bash
git clone https://github.com/TheGudwinn/kae-mods.git
cd kae-mods
pnpm install
pnpm tauri dev                                        # app with hot reload
pnpm build                                            # type check and build the interface
cargo test --manifest-path src-tauri/Cargo.toml
```

`pnpm dev` in a plain browser shows the interface with sample data. Tests marked `#[ignore]` reach the real GameBanana:
`cargo test --test live_mods_flow -- --ignored --nocapture`.

## Credits

Source 2 decoding follows [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat) (MIT). Details are in [third-party notices](THIRD-PARTY-NOTICES.md).

## License

Copyright 2026 TheGudwinn and edgem. [PolyForm Strict License 1.0.0](LICENSE): free for noncommercial use; distributing the app, changing it or building on it needs our permission. Versions up to 0.3.1 were released under GPL-3.0 and stay under it. See also [third-party notices](THIRD-PARTY-NOTICES.md).

Kae Mods is a community project, not affiliated with Valve Corporation. Deadlock is a trademark of Valve Corporation.
