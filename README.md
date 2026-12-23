<p align="center"><img src="src/res/memreduct.svg" width="82" alt=""></p>
<h1 align="center">Mem Reduct Rust</h1>
<p align="center">Live memory monitoring and on-demand cleanup for Windows 10 and 11 · x64</p>
<p align="center">
  <a href="https://github.com/hikiasi/memreduct-rust/releases/latest"><img alt="version" src="https://img.shields.io/github/v/release/hikiasi/memreduct-rust?style=flat-square&amp;label=version&amp;color=35be9b"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/releases"><img alt="downloads" src="https://img.shields.io/github/downloads/hikiasi/memreduct-rust/total?style=flat-square&amp;label=downloads&amp;color=3789db"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/issues"><img alt="issues" src="https://img.shields.io/github/issues/hikiasi/memreduct-rust?style=flat-square&amp;label=issues&amp;color=db8a39"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/graphs/contributors"><img alt="contributors" src="https://img.shields.io/github/contributors/hikiasi/memreduct-rust?style=flat-square&amp;label=contributors&amp;color=9676df"></a>
  <a href="https://github.com/hikiasi/memreduct-rust/blob/master/LICENSE"><img alt="license" src="https://img.shields.io/github/license/hikiasi/memreduct-rust?style=flat-square&amp;label=license&amp;color=64748b"></a>
</p>
<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="https://github.com/hikiasi/memreduct-rust/releases/latest">Download</a> · <a href="#screens">Screenshots</a> · <a href="#performance">Measurements</a></p>

<p align="center"><img src="docs/screenshots/en/main.png" width="45%" alt="Dark theme"> <img src="docs/screenshots/en/light.png" width="45%" alt="Light theme"></p>

[hikiasi](https://github.com/hikiasi) rewrote [Henry++’s Mem Reduct](https://github.com/henrypp/memreduct) in Rust. This independent fork keeps the familiar memory controls and adds a quick cleanup mode, a responsive native Win32 interface, and custom themes. It ships with 31 language choices and needs no separate runtime.

## Get started

1. Open the [latest release](https://github.com/hikiasi/memreduct-rust/releases/latest). Choose **setup.exe** for a per-user installation or **bin.7z** for the portable build. The PDB archive contains debugging symbols.
2. For portable use, extract the whole archive into a writable folder. Keep `portable.dat` next to `memreduct.exe` to store settings there.
3. Start the app to monitor physical memory, the page file and the system cache. Windows asks for administrator rights when cleaning. You can also request elevation at startup.

| Control | Action |
|---|---|
| Enter | Clean the regions selected in settings |
| Ctrl + Enter | Run the fixed four-step quick cleanup |
| F2 | Configure thresholds, intervals, global hotkey, tray actions and colors |
| F10 | Open the application menu |
| Esc, Alt + F4, or × | Hide the window in the tray |
| Menu → Exit | Stop monitoring and quit |

The tray icon displays RAM usage. By default, left-click shows or hides the window, middle-click requests cleanup and right-click opens the tray menu. Avoid running two automatic cleaners at once.

Windows uses spare memory for caching. Clearing working sets can increase disk reads when an app needs those pages again. Full cleanup includes flushing volumes and modified pages, which may temporarily slow the machine. A higher free-memory reading alone does not establish a speedup.

<a id="performance"></a>

## Why rewrite it in Rust?

The goal was to keep the UI usable while Windows processes memory requests. A single worker owns each cleanup job and reports progress to the window. Repeated clicks cannot start a second concurrent job. The renderer reuses its drawing buffer, the monitor caches settings, and localization loads strings on demand. No web view or external Rust runtime is required.

In two standard runs, page combining alone took **1,288 and 1,238 ms**. Quick cleanup leaves that step out. It trims working sets and the system file cache, releases priority-zero standby pages and reconciles the registry cache. It leaves the normal selection untouched.

| Local x64 test | Run 1 | Run 2 |
|---|---:|---:|
| Standard, five regions | 2,269 ms | 1,419 ms |
| Quick, four regions | 232 ms | 276 ms |

All 18 operations succeeded. The longest of 273 window-message round trips was **4.19 ms**. Private memory after the series was **2.25 MiB** for Rust and **3.98 MiB** for the installed original. The Rust working set was larger (3.62 vs 0.84 MiB). The optimized GNU executable shrank from 1,063,725 to 629,760 bytes across Rust builds. The original executable was 396,288 bytes.

These are local pre-release measurements on one machine with changing cache state. The original was idle, the workloads differed, and the published build uses MSVC. No direct speed comparison with the original was performed.

<a id="screens"></a>

## Screenshots

<table>
<tr><td width="50%"><strong>General</strong><br><img src="docs/screenshots/en/general.png" width="100%" alt="General"></td><td width="50%"><strong>Memory cleanup</strong><br><img src="docs/screenshots/en/memory.png" width="100%" alt="Memory cleanup"></td></tr>
<tr><td width="50%"><strong>Tray appearance</strong><br><img src="docs/screenshots/en/appearance.png" width="100%" alt="Tray appearance"></td><td width="50%"><strong>Tray actions</strong><br><img src="docs/screenshots/en/tray.png" width="100%" alt="Tray actions"></td></tr>
<tr><td width="50%"><strong>Custom theme</strong><br><img src="docs/screenshots/en/themes.png" width="100%" alt="Custom theme"></td><td width="50%"><strong>Confirmation</strong><br><img src="docs/screenshots/en/confirm.png" width="100%" alt="Confirmation"></td></tr>
</table>

## Updates and verification

**Check for updates** opens this fork’s latest GitHub release. Optional periodic checks ask before opening a new release. Nothing is installed silently.

Compare the key fingerprint below before importing the [public key](releases/hikiasi.asc). With GnuPG installed, run these commands from the download folder. A detached OpenPGP signature is separate from Windows Authenticode.

`8EDA487FB2E57F986FAA8B4EB4DBCC06BAAA3EE7`

```powershell
gpg --show-keys --fingerprint hikiasi.asc
gpg --import hikiasi.asc
gpg --verify memreduct-3.5.3-setup.exe.sig memreduct-3.5.3-setup.exe
Get-FileHash memreduct-3.5.3-setup.exe -Algorithm SHA256
```

## Build from source

```powershell
cargo test --locked --all-targets
cargo build --locked --release
```

Use stable Rust MSVC x64, Visual Studio C++ Build Tools and the Windows SDK. To package the build, install 7-Zip and Inno Setup 6 and run `./scripts/package.ps1` in PowerShell 7. [Report an issue](https://github.com/hikiasi/memreduct-rust/issues/new/choose) with your Windows version, app version and selected regions.

## Credits and license

Original **Mem Reduct** © 2011–2026 [Henry++](https://github.com/henrypp/memreduct). Rust rewrite and new icon by [hikiasi](https://github.com/hikiasi). Thanks to the original translators and contributors. Distributed under the [GNU General Public License v3](LICENSE).
