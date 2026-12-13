<p align="center">
  <img src="crates/jbl-desktop/icons/icon.png" alt="Auralis Logo" width="112" />
</p>

<h1 align="center">Auralis — Native JBL Bluetooth Controller &amp; Audio Sync for Windows</h1>

<p align="center">
  <a href="README.md">🇧🇷 Português (Brasil)</a> &nbsp;•&nbsp; <strong>🇺🇸 English</strong>
</p>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.4.1-DFC08E?style=for-the-badge&logo=github&logoColor=08090B" alt="Release v1.4.1" />
  </a>
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/Windows-x64_%26_ARM64_Native-0078D4?style=for-the-badge&logo=windows" alt="Windows x64 and ARM64 Native" />
  </a>
  <img src="https://img.shields.io/badge/Rust_+_Tauri_v2-~6_MB_RAM_(Tray)-1F2228?style=for-the-badge&logo=rust&logoColor=D4AF7A" alt="Rust + Tauri v2" />
  <a href="https://github.com/ArthurA32">
    <img src="https://img.shields.io/badge/Creator-ArthurA32-1F2937?style=for-the-badge&logo=github" alt="Creator ArthurA32" />
  </a>
  <img src="https://img.shields.io/badge/Free_%26_Open_Source-5EC28A?style=for-the-badge" alt="Free and Open Source" />
</p>

<p align="center">
  <strong>The missing JBL Portable / JBL One app for Windows 10 &amp; 11 (x64 &amp; ARM64).</strong><br/>
  Built from scratch in <strong>Rust + WinRT BLE + WASAPI DSP</strong> to control <strong>25 JBL speakers</strong> (PartyBoost, Auracast, Protocol 4, real Equalizer, exact Battery &amp; Feedback Tones) and <strong>sync incompatible JBL speaker generations together</strong> — right from your PC, with zero phone dependency.
</p>

<p align="center">
  <img src="docs/screenshots/00_auralis_v140_showcase.png" alt="Auralis v1.4.0 — Compact OLED Dock, Live Auracast Multi-Speaker, 7-Band Parametric EQ & WASAPI Audio Sync" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/ArthurA32/auralis/releases/latest">
    <img src="https://img.shields.io/badge/⬇️_DOWNLOAD_AURALIS_v1.4.1_(UNIVERSAL_x64_+_ARM64_•_8.18_MB)-DFC08E?style=for-the-badge&logo=windows&logoColor=08090B" alt="Download Auralis v1.4.1 Universal" />
  </a>
</p>

---

## ⚡ In 30 Seconds — What JBL Never Built (and Auralis Fixes)

Every owner of mixed old and new JBL speakers knows the exact same frustration: one of the largest audio brands on Earth **never released a Windows desktop app** and **broke cross-generation pairing** between **PartyBoost** and **Auracast**. That is why **Auralis** was built from scratch:

| ❌ What JBL Never Built | ✅ What Auralis Delivers on Windows |
| :--- | :--- |
| **No official Windows app** (no *JBL Portable* or *JBL One* for PC — you are forced to grab your phone for EQ, battery or PartyBoost/Auracast). | **Real native Bluetooth LE control on PC (x64 & ARM64):** hardware EQ, exact battery %, PartyBoost, Auracast, feedback tones & background low-battery alerts (`~6 MB` RAM). |
| **PartyBoost and Auracast CANNOT link together** (if you own an older PartyBoost speaker and a newer Auracast speaker, JBL locks you out from playing them together). | **Built-in `Audio Sync` (WASAPI DSP):** play **different JBL generations & protocols simultaneously** on Windows (e.g., **Boombox 3** + **Auracast Xtreme 4 & Flip 7 pair** = **3 speakers playing in sync!**). |
| **No delay alignment between Bluetooth speakers** (Bluetooth codecs drift and echo if you try routing to two outputs manually). | **1 ms delay / advance alignment:** if one speaker is slightly behind or ahead, slide the **Delay Equalizer** in 1 ms steps (zero clicks, 15 ms cosine crossfade + PI Anti-Drift) until they lock in phase. |
| **Bloated apps** that pull in your neighbors' speakers in apartment buildings and force separate installers per CPU. | **Ultra-light OLED Dock UI**, **anti-neighbor filter** (only adds speakers connected to your PC's Bluetooth) & **1 Universal Installer (`8.18 MB`)** that auto-detects **x64** or **ARM64**. |

---

## 🎚️ Quick Mini-Tutorial — Syncing Incompatible JBL Speakers with `Audio Sync` (PartyBoost + Auracast!)

Want to play an older **PartyBoost** speaker (e.g., Boombox 3 / Charge 5 / Flip 6 / Xtreme 3) together with a newer **Auracast** speaker (e.g., Flip 7 / Charge 6 / Xtreme 4 / Go 4)? Takes 30 seconds:

1. **Connect via Windows Bluetooth:** connect both speakers to your PC's Bluetooth *(pro tip for 3 speakers like Boombox 3 + Xtreme 4 + Flip 7: connect Boombox 3 and Xtreme 4 to Windows Bluetooth, then enable **Auracast** between Xtreme 4 & Flip 7 inside the `Caixas & BLE` tab)*.
2. **Switch to the `Audio Sync` tab:** pick your PC audio input *(or enable the **1-click FxSound Virtual Bridge**)* and select your two speakers in **Output A** and **Output B**.
3. **Click `▶ Start Routing` (`Iniciar Roteamento`):** your PC audio plays on both outputs (or all 3 speakers!) at the same time, with bidirectional **AVRCP hardware volume** synced to the physical `+ / -` buttons on each speaker.
4. **Fine-tune delay or advance (`1 ms`):** hear a slight echo because one speaker is behind or ahead? Drag the **Delay Equalizer** slider *(or tap `-10 / -1 / +1 / +10 ms` / `← →` arrow keys with the built-in **Sync Metronome**)* until the beat snaps into perfect phase. Save as a **Preset** — done!

---

## 📥 Download, Universal Installer & Security Verification

👉 **[Download Auralis v1.4.1 (`Auralis_Setup_Universal.exe` — 8.18 MB)](https://github.com/ArthurA32/auralis/releases/latest)**

- **Single Universal Installer (`x64` + `ARM64`):** automatically detects your CPU via Win32 `kernel32::IsWow64Process2` and installs the **100% native** binary:
  - **Windows x64 (`PE 0x8664`)** on Intel / AMD PCs;
  - **Windows ARM64 (`PE 0xAA64`)** on Snapdragon / ARM laptops (tested on real hardware: **Samsung Galaxy Book Go Snapdragon 7c Gen 2**).
- **No Admin / UAC required:** installs cleanly into `%LOCALAPPDATA%\Auralis` with zero external DLLs (static CRT & `WebView2Loader`).
- **Background Tray Mode (`~6–10 MB` RAM):** closing the window shuts down WebView2 completely while keeping both **Audio Sync** and the **Universal Bluetooth Battery Monitor** running silently in Rust.
- **Built-in GitHub Auto-Updater:** checks releases without API rate-limit failures (`HTTP 403` fallback), verifies SHA-256, and upgrades silently via `/UPDATE /AUTO_RESTART`.

> 🛡️ **Windows SmartScreen Note:** Because Auralis is a free, independent open-source project without a paid commercial code-signing certificate, Windows Defender SmartScreen may show a blue *"Windows protected your PC"* prompt on first run (*More info → Run anyway*). **100% of the source code is public in this repository** — you can audit it, compile it yourself with `cargo build`, or verify the official release hash:
> - **`Auralis_Setup_Universal.exe` (v1.4.1) SHA-256:** `424A5FCE8E8F8448452511114628351C5405F632FD61F15A00ED3FB6A0AF362A`
> - **v1.4.1 Reliability Hotfix:** eliminated an infinite BLE/UI freeze caused by unbounded WinRT GATT calls holding the async session lock (`op.Cancel()` timeouts + lock-free snapshot refresh + 18s UI watchdog).

---

## 📸 Screenshots (v1.4.0 Compact OLED Dock UI)

| **Compact OLED Dock — My Speakers & Quick Control** | **Live Auracast Multi-Speaker & 7-Band Parametric EQ** |
| :---: | :---: |
| ![My Speakers OLED Dock](docs/screenshots/01_minhas_caixas.png) | ![Multi-Speaker and EQ](docs/screenshots/02_multicaixas_eq.png) |

| **Integrated Audio Sync (WASAPI Loopback + 1 ms Delay + AVRCP)** | **Anti-Neighbor Filter & On-Demand `+ Nearby` Drawer** |
| :---: | :---: |
| ![WASAPI Audio Sync](docs/screenshots/03_audio_sync.png) | ![Anti-Neighbor Filter](docs/screenshots/04_filtro_antivizinhos.png) |

| **Native GitHub Auto-Updater (Universal x64/ARM64 + SHA-256)** |
| :---: |
| ![Universal Auto-Updater](docs/screenshots/05_auto_updater.png) |

---

## 🔊 Supported Speakers — All 25 Official JBL PartyBoost & Auracast Models

Includes **142 real 3D studio WebP photos** covering every factory color across all 25 JBL Portable models:

### 1. Hardware-Verified on Real Silicon (PC x64 & Galaxy Book Go ARM64)
| Model | PID | Protocols | Hardware EQ Engine | Verified Behavior |
| :--- | :---: | :---: | :---: | :--- |
| **JBL Boombox 3** | `0x206D` | **PartyBoost only** (`0xAA`) | 3-band (`-2` to `+2 dB`) | Fixed Harman's own config bug (never shows Auracast); 1-click PartyBoost start from PC. |
| **JBL Xtreme 4** | `0x20DC` | **PartyBoost + Auracast** (`0xAA`) | 5-band Q29 IIR Biquad + Presets | Full dual-protocol support + `PID 0x0000` phantom beacon filter; live BLE control during Auracast audio. |
| **JBL Flip 7** | `0x2107` | **Auracast only** (`0xAA`) | 7-band Float32 BE Parametric + Presets | Rotating BLE RPA deduplication via `(PID, CRC-16/IBM)`; 100% live BLE battery, EQ & group stop during audio. |

### 2. Classic `0x0057` / `0xAA` Family (14 Additional Models — Official Spec)
- **PartyBoost (no EQ):** **JBL Flip 5** (`0x1F31`), **JBL Pulse 4** (`0x1F56`)
- **PartyBoost + 3-band EQ:** **JBL Boombox 2** (`0x1F53`), **JBL Xtreme 3** (`0x202F`), **JBL Charge 5** (`0x2040`), **JBL Flip 6** (`0x204F`), **JBL Pulse 5** (`0x2050`)
- **Auracast + 5-band EQ:** **JBL Go 4** (`0x20E4` / `0x210A`), **JBL Go 4 DUO L/R** (`0x215C` / `0x2181`), **JBL Clip 5** (`0x20F5`)
- **Auracast + 7-band EQ:** **JBL Charge 6** (`0x20E3`), **JBL Tuner 3** (`0x214C`)

### 3. 2025/2026+ Generation — Protocol 4 (`00 DD` + `0xFDDF` Format 6) *(Experimental)*
Isolated cleanly from `0xAA` and verified via official SDK golden-vector unit tests:
- **Flagship 7-band `EQInfo (0x0E02)`:** **JBL Boombox 4** (`0x214E`), **JBL Xtreme 5** (`0x2169`), **JBL Pulse 6** (`0x218B`), **JBL Clip 6** (`0x21A2`)
- **Compact / Essential 7-band `SetEQ (0x0E7F)`:** **JBL Grip** (`0x2132`), **JBL Go 5** (`0x2168`), **JBL Charge Essential 3 SE** (`0x218A`), **JBL Flip Essential 3 SE** (`0x2185`)
*(Have one of these 2025/2026 speakers? Open an [Issue](https://github.com/ArthurA32/auralis/issues) with your test feedback!)*

---

## ⚠️ Known JBL Firmware Limitation: PartyBoost vs. Auracast on Windows

When two speakers are linked in **PartyBoost** while audio is playing, **JBL's own speaker firmware forcibly closes open BLE GATT sessions** (`HRESULT 0x80000013 — RO_E_CLOSED`) and switches advertising to `ADV_NONCONN_IND`. On Android, JBL's app falls back to proprietary **GATT-over-BR/EDR** (Classic Bluetooth), which Windows does not expose to apps. Therefore, no Windows app can toggle PartyBoost off via software once paired audio starts — press the physical PartyBoost button once on the speaker to unlink.

**In Auracast (e.g., Xtreme 4 + Flip 7), this limitation does NOT exist:** both BLE tunnels stay 100% alive during active audio playback for live battery, EQ, and software group stop. Full wire-level bench report: [docs/MAPEAMENTO_BANCADA_BLE.md](docs/MAPEAMENTO_BANCADA_BLE.md).

---

## 🛠️ Build from Source (Windows x64 & ARM64)

```powershell
# Run all 39 workspace unit tests (WASAPI DSP, BLE, Protocol 4, Anti-Neighbor filter, Updater)
cargo test --workspace

# Build native Windows x64 (PE 0x8664)
cargo build --release -p jbl-desktop

# Cross-compile native Windows ARM64 (PE 0xAA64)
$env:PATH = "C:\Program Files\LLVM\bin;$env:PATH"
cargo build --release --target aarch64-pc-windows-msvc -p jbl-desktop

# Package the Universal Installer (x64 + ARM64)
& "C:\Program Files (x86)\NSIS\makensis.exe" /DAPP_VERSION=1.4.0 installer\auralis.nsi
```

---

## 👨‍💻 Author & Disclaimer

- **Creator:** **Arthur ([@ArthurA32](https://github.com/ArthurA32))** | **Engineering & Automation:** Antigravity
- **Current Release:** **v1.4.1 (Build #13)** — 100% Free & Open Source.

> **Disclaimer:** *Auralis* is an independent open-source project and is not affiliated with, sponsored by, or endorsed by Harman International or JBL.
