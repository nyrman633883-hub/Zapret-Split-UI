# Zapret Split GUI

Native Rust desktop GUI and **Per-Application / Per-Site Split DPI** controller for **Zapret 2 (`winws2.exe`)** on Windows.

![Zapret Split GUI](docs/preview.png)

## Features / Возможности

- **Per-Application Split DPI (`lua/zapret-app-split.lua` + Win32 IP Helper API)**
  - Real-time Windows socket-to-process tracking (`GetExtendedTcpTable` / `GetExtendedUdpTable` -> PID -> `.exe`).
  - **Blacklist** (DPI for all apps except excluded) and **Whitelist** (DPI only for selected apps) modes.
  - Per-app routing: **Direct (Exclude)**, **Base Strategy**, or **Dedicated Custom Strategy** per `.exe`, plus optional **Force All Traffic** with custom TCP/UDP ports.
- **Per-Site, IP & Port Split DPI**
  - Ordered `winws2.exe` multi-profile compiler for domain, IP/CIDR, port, and L7 rules.
  - Dedicated strategy per site group, direct exclusions, Auto-Hostlist, optional raw `--lua-desync` overrides, and compiled command preview.
- **Strategy Auto-Finder & Watchdog**
  - Automated strategy benchmark across Discord, YouTube, and Cloudflare with latency ranking and 1-click apply.
  - Background **Watchdog** that monitors reachability and automatically restarts or switches to a fallback strategy.
- **Structured Domain & IP List Manager**
  - Searchable item view + Raw text editor, automatic URL-to-domain normalization, 1-click Service Packs (Discord, YouTube, Twitch, Meta, X, OpenAI, Spotify, Telegram, RU Direct), deduplication/sorting, `.txt` import/export, and online IPSet updates.
- **Full Zapret 2 Control & Diagnostics**
  - Standalone `winws2.exe` runner + Windows Service (`zapret`) installer/remover (compatible with `service.bat`).
  - Controls for Game Filter, IPSet Filter, YouTube WS, and Active UDP Fakes (`ACTIVE_DISCORD_UDP.bin`, `ACTIVE_GAME_UDP.bin`).
  - System diagnostics, TCP Timestamps fix, conflicting service cleanup, Discord cache cleaner, parallel `targets.txt` reachability tester, Windows autostart, `.json` profile export/import, System Tray, **Dark / Light theme**, and full **RU / EN** localization.

## Build from Source

Requires Rust (`cargo`). To keep the repository directory clean without a large `target/` folder inside it:

```powershell
$env:CARGO_TARGET_DIR = "$env:TEMP\zapret-gui-target"
cargo build --release
Copy-Item "$env:CARGO_TARGET_DIR\release\zapret-gui.exe" ".\zapret-gui.exe" -Force
```

Run `zapret-gui.exe` as **Administrator** (or click **Relaunch as Admin** in the top bar).

## Releases (GitHub Actions)

Push a version tag (e.g. `git tag v0.2.0 && git push origin v0.2.0`) or run the **Build Windows Release** workflow manually to automatically build and publish `zapret-gui-windows-x64.zip`.

## License & Attribution

- The Rust GUI and Split-DPI orchestrator are licensed under the **MIT License** — see [LICENSE](LICENSE).
- Third-party components (`bol-van/zapret`, `Flowseal/zapret-discord-youtube`, `WinDivert`, `Cygwin`, and Rust crates) retain their original licenses — see [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
