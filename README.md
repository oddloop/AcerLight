# AcerLight

[한국어 README](README.ko.md) · [Reverse Engineering Notes (EN)](docs/REVERSE_ENGINEERING.md) · [역공학 기술 노트 (KO)](docs/REVERSE_ENGINEERING.ko.md)

> Unofficial open-source Windows utility for Acer laptops. Not affiliated with Acer Inc.

A standalone Windows 10/11 system tray and CLI utility for Acer laptops. It controls **80% / 100% battery charge limits** and **Silent / Normal / Performance thermal modes** directly through Windows ACPI-WMI (`root\WMI`), without running AcerSense or its background agent services.

Written in Rust with Win32 FFI and native COM (`IWbemLocator` / `IWbemServices` / `ITaskService`) and no external crates (~339 KB standalone `.exe`, no runtime required).

---

## Download

Grab the latest standalone `AcerLight.exe` (Windows x64) from [GitHub Releases](https://github.com/oddloop/AcerLight/releases/latest) — no installer or runtime required.

> **Check your build:** Run `.\AcerLight.exe --version | Out-Host` (`1.2.0`+) and `.\AcerLight.exe --help | Out-Host` to verify `auto <on|off|status>` and `fan release` support.

---

## Why AcerLight?

To flip two simple switches (**80% battery charge limit** and **Silent / Normal / Performance**), modern Acer laptops ship an Electron/Angular `AcerSense` app plus multiple `LocalSystem` background services (`AcerQAAgent`, `AcerCCAgent`, `AcerDIAgent`, `AcerServiceSvc`, `AcerEZSvc`, `AcerDeviceEnablingServiceV2`).

**AcerLight** talks straight to the firmware's ACPI-WMI endpoints:
- **`root\WMI:BatteryControl`** (`{79772EC5-04B1-4BFD-843C-61E7F77B6CC9}`) — 80% / 100% charge limit (shared across Swift, Aspire, TravelMate, Nitro, and Predator lines)
- **`root\WMI:APGeAction`** — `Normal` (`0x0000_0007`), `Silent` (`0x0002_0007`), `Performance` (`0x0003_0007`) with readback verification (`0x60000` / `0x60200` / `0x60300`)

---

## Features

- **Standalone native binary**: Single ~339 KB `.exe` with no .NET Runtime, Electron, or custom kernel drivers.
- **On-demand non-blocking queries & opt-in `Auto` mode**:
  - In manual modes, hardware state is queried off the UI thread only when opening the tray menu, clicking an action, or running a CLI command (zero background polling, Windows EcoQoS, idle working-set trimming).
  - **`Auto (Normal <-> Performance)` mode**: When enabled in the tray, monitors CPU usage (`GetSystemTimes`) plus driverless Intel IPF WMI telemetry (`EsifDeviceInformation` package power & CPU temperature) every 2s (measured `~0.04%` CPU, `~2.8 MB` working set on SFG16-71).
    - Keeps **`Normal`** at idle/light load (`0 / 0 RPM` silent on SFG16-71 V1.14), automatically promotes to **`Performance`** on sustained AC load (`CPU >= 35%`, `PKG >= 25 W`, or `TCPU >= 78°C` for 4s), and returns to **`Normal`** after cooling/idle (`CPU <= 15%`, `PKG <= 15 W`, `TCPU <= 60°C` for 16s) or immediately on battery (DC). Also re-syncs AC Launch Manager fan mapping on resume/AC reconnect.
- **2-Tier Safe Auto-Diagnosis (no blind hardware writes)**:
  - **Tier 1 (Automatic, Read-Only)**: On launch, probes `BatteryControl` and `APGeAction.GetFunction(7)` without writing a single byte.
    - If `BatteryControl` returns `0` or `1`, **80% / 100% charge limit enables automatically** (even on Nitro/Predator models that use a different fan controller).
    - If `APGeAction.GetFunction(7)` returns Acer's distinctive thermal signature (`0x60000` / `0x60200` / `0x60300`), **Silent / Normal / Performance enables automatically** even on unverified models.
    - If an endpoint is absent or returns an unknown value, that control stays safely read-only.
  - **Tier 2 (Opt-In Round-Trip Self-Test)**: Run `AcerLight.exe self-test --confirm-write` to explicitly test writing an alternate mode, verifying readback, and restoring your original mode automatically.
- **1-Click System Tray Menu**: Left-click or right-click the tray icon for instant flat switching (`Auto (Normal <-> Performance)`, `Normal`, `Silent`, `Performance`, `Charge Limit 80%`, `Full Charge 100%`), `Copy Diagnostics`, and clean `TaskbarCreated` recovery after Explorer restarts.
- **UAC-Free Startup & One-Shot Boot Mode (Task Scheduler COM API)**:
  - Registers tasks directly through the Windows Task Scheduler 2.0 COM interface (`ITaskService` / `ITaskFolder`) in memory, with no `schtasks.exe` subprocesses or temporary XML files.
  - Verifies admin-only ownership, write ACLs, and non-reparse paths under `Program Files` before registering privileged tasks. When enabled from a portable user-writable folder (such as `Downloads` or `Desktop`), AcerLight automatically stages a locked-down copy under `%ProgramFiles%\AcerLight\AcerLight.exe` first.
  - **Start with Windows**: Registers a `HighestAvailable` Logon Task (`AcerLight_Tray`) with battery power enabled so the tray starts silently at logon with zero UAC prompts.
  - **Boot Mode**: Registers a `SYSTEM` one-shot task (`AcerLight_BootMode`) with per-attempt WMI timeouts inside the `--wait` deadline (default 120s), applies your chosen mode once, logs the result, and exits immediately with no resident process.
- **Full Scriptable CLI**: `probe`, `status [--json]`, `auto <on|off|status>`, `mode get|set`, `fan release`, `charge get|set`, `self-test --confirm-write`, `boot-apply`, and `startup`.

---

## Compatibility & Testing Status

| Feature | WMI Endpoint | Status |
|---|---|---|
| **Battery Charge Limit (80% / 100%)** | `root\WMI:BatteryControl` | Verified on **Acer Swift Go 16 OLED (`SFG16-71`)**; standard Acer WMI GUID shared widely across Swift / Aspire / TravelMate / Nitro / Predator — auto-enabled via read-only probe |
| **Thermal Mode (`Silent / Normal / Performance`)** | `root\WMI:APGeAction` | Verified on **Acer Swift Go 16 OLED (`SFG16-71`)**; auto-enabled on other Acer laptops whose `APGeAction.GetFunction(7)` matches `0x60000 / 0x60200 / 0x60300` |
| **Custom PWM Fan Curve / RPM** | — | **Not included** (see [Reverse Engineering Notes](docs/REVERSE_ENGINEERING.md#8-negative-results--dead-ends-why-no-arbitrary-fan-curve-is-shipped)) |

> **Have another Acer laptop?** Run `.\AcerLight.exe probe | Out-Host` from an elevated PowerShell (100% read-only!) or click **Copy Diagnostics** in the tray menu and open an Issue to help expand the verified model list!

---

## Swift SFG16-71 / BIOS V1.14 fan mapping (source build)

On this machine **Normal can spin faster than Performance** if only the profile is written. When starting from a recognized mode on AC, tray mode selection, `mode set` and `boot-apply` also enable the **Launch Manager** flag used at Quick Access initialization. Selecting the current mode works too. Other machines, other BIOS versions, DC and unknown power states do not trigger this extra write, even with `--force`.

With OEM agents stopped at about 23.5 W CPU package power, the two fans averaged **3,750 / 3,813 RPM** in Silent, **5,711 / 5,626 RPM** in Normal and **6,727 / 7,042 RPM** in Performance. These are observations under one workload, not fixed speed targets.

- **Power note:** This is not a fan-only flag. The test unit boosted past the previous 35 W ceiling. Peak CPU power and temperature can increase even in Silent.
- `mode get` reports the selector, not RPM or flag state. Neither `probe` nor `self-test` changes that flag. The round-trip test requires a recognized, restorable mode.
- **Undo:** with `AcerQAAgentSvis` not running, run `.\AcerLight.exe fan release | Out-Host` in elevated PowerShell. This clears the flag without changing the mode. Exiting or unplugging does not automatically clear it. The next eligible mode set (including a scheduled one) enables it again.
- Resume, hotkeys and battery behavior remain unverified. If the flag is reset, e.g. when Quick Access stops, reapply the mode on AC. [Measurements (KO)](docs/THERMAL_MODE_VERIFICATION.ko.md) · [Read-only Intel policy check](tools/Read-SwiftPolicy.ps1)

## Usage

### Tray Mode
Double-click `AcerLight.exe` (prompts once for Administrator privileges via UAC, required for `root\WMI`).  
To launch automatically at logon without UAC prompts, check **Start with Windows** in the tray menu.

### CLI Mode (Elevated PowerShell / Terminal)

> **Tip**: Because `AcerLight.exe` uses the Windows GUI subsystem (so double-clicking and Task Scheduler never flash a console window), pipe to `| Out-Host` in PowerShell when you want synchronous console output.

```powershell
# Read-only hardware & WMI compatibility probe
.\AcerLight.exe probe | Out-Host

# Current status (human-readable or JSON)
.\AcerLight.exe status | Out-Host
.\AcerLight.exe status --json | Out-Host

# Thermal mode (verified readback after write)
.\AcerLight.exe mode get | Out-Host
.\AcerLight.exe mode set silent | Out-Host
.\AcerLight.exe mode set normal | Out-Host
.\AcerLight.exe mode set performance | Out-Host

# Auto mode (Normal <-> Performance) & live telemetry status
.\AcerLight.exe auto on | Out-Host
.\AcerLight.exe auto off | Out-Host
.\AcerLight.exe auto status | Out-Host

# Battery charge limit (verified readback after write)
.\AcerLight.exe charge get | Out-Host
.\AcerLight.exe charge set 80 | Out-Host
.\AcerLight.exe charge set 100 | Out-Host

# Explicit opt-in round-trip self-test (writes alternate mode -> verifies -> restores original)
.\AcerLight.exe self-test --confirm-write | Out-Host

# Task Scheduler automation (no UAC prompts)
.\AcerLight.exe startup tray on | Out-Host
.\AcerLight.exe startup boot-mode normal | Out-Host
.\AcerLight.exe startup boot-mode off | Out-Host
```

Settings (`settings.ini`) and logs are written strictly under `%LOCALAPPDATA%\AcerLight\` (or `%ProgramData%\AcerLight\boot.log` for `SYSTEM` boot tasks), never next to the `.exe`.

---

## Reverse Engineering Notes

This repository also includes the full technical write-up of how AcerSense 5.0's Electron/MQTT/WebSocket stack, `fastprox.dll` WMI calls, `ASMSvc` named-pipe temperature telemetry, and ACPI DSDT firmware primitives were analyzed — including negative results and dead ends:

- English: [docs/REVERSE_ENGINEERING.md](docs/REVERSE_ENGINEERING.md)
- 한국어: [docs/REVERSE_ENGINEERING.ko.md](docs/REVERSE_ENGINEERING.ko.md)

---

## Build & Test

Requires **Windows 10/11**, **Rust (MSVC toolchain)**, and **Windows 10/11 SDK** (`rc.exe` via Visual Studio Build Tools). Zero crates are downloaded.

```powershell
# Run unit + live COM/WMI ABI tests and build optimized release EXE
.\build.ps1 -Test

# Or directly with Cargo
cargo test
cargo build --release
```

Output: `target\release\AcerLight.exe`.

---

## License

[MIT](LICENSE)
