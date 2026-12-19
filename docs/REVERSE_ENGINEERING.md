# AcerSense 5.0 & Direct WMI Reverse Engineering Notes

> **Scope**: Hardware and software reverse engineering performed primarily on an **Acer Swift Go 16 OLED (`SFG16-71`, Intel 13th Gen)** running Windows 11.  
> **Goal**: Identify the exact low-level control paths for **battery charge limiting (80% / 100%)** and **thermal/operating modes (`Silent / Normal / Performance`)**, separate UI bloat from firmware transport, and honestly document both confirmed mechanisms and dead ends.

---

## 1. Executive Summary

`AcerSense 5.0` is not a thin Windows settings wrapper. On modern Acer laptops, toggling a simple 80% charge cap or switching from `Normal` to `Silent` normally travels through **four layers**:

```text
AcerSense Electron/Angular UI
  ├─► wss://localhost:15150/mqtt    (App-internal DDSC broker)
  ├─► wss://localhost:5141          (AcerQAAgent.exe  -> Quick Access / Modes)
  ├─► wss://localhost:4343          (AcerCCAgent.exe  -> Care Center / Battery)
  ├─► wss://localhost:4449          (AcerDIAgent.exe  -> Device Info)
  └─► TLS ::46760 / TCP 46753       (ASMSvc / AcerSysMonitorService / AcerSysHardwareService)
        └─► Windows ACPI-WMI (root\WMI) / OEM HID / Embedded Controller (EC)
```

By tracing the agent services down to `fastprox.dll` (`IWbemClassObject::Put`) and inspecting local ACPI-WMI definitions, **both core controls bypass the entire Electron UI and QA/CC/DI agent stack**:

| Control | Confirmed Direct Path | Namespace / Method | Privileges |
|---|---|---|---|
| **Battery Charge Limit (80% / 100%)** | `BatteryControl` WMI | `root\WMI:BatteryControl` · `GetBatteryHealthControlStatus` (ID 20) / `SetBatteryHealthControl` (ID 21) | Administrator / `SYSTEM` |
| **Thermal / Usage Mode (`Silent / Normal / Performance`)** | `APGeAction` WMI | `root\WMI:APGeAction` · `GetFunction` (ID 2) / `SetFunction` (ID 1) | Administrator / `SYSTEM` |

---

## 2. AcerSense Multi-Layer IPC Architecture

### 2.1 Internal MQTT Bus (`15150`)
`AcerSense.exe` embeds an Electron/Angular frontend plus a native addon (`xsense_native.node`) and runs a local MQTT-over-WebSocket broker at `wss://localhost:15150/mqtt`.
- Categories observed: `PWARuntime`, `XSenseApp`, `XSenseService`
- Topic pattern: `call_<category>`, `reply_<category>`, `broadcast_<category>`
- **Finding**: Port `15150` is only app-internal plumbing and is **not** the firmware control endpoint.

### 2.2 Local Agent WebSockets (`5141`, `4343`, `4449`)
The renderer opens direct local WebSockets to three `LocalSystem` services:

| Port | Service Binary | Role | Key Commands |
|---|---|---|---|
| `5141` | `AcerQAAgent.exe` | Quick Access / Operating Modes | `SystemUsageControl`, `SystemUsageModes`, `SystemUsageModeCapability` |
| `4343` | `AcerCCAgent.exe` | Care Center / Battery Health | `BatteryHealthy`, `BatteryInformation`, `BatteryAdaptiveCharging`, `BatteryBoundary` |
| `4449` | `AcerDIAgent.exe` | Device / SMBIOS Inventory | System / storage / BIOS queries |

#### Protocol & Trust Boundary Notes
- Packet framing uses JSON with `PacketType`: `1` (auth), `2` (request), `3` (response), `9` (error).
- Authentication uses an AES-128-ECB challenge/response whose static handshake material is embedded inside the renderer bundle.
- **Security boundary observation**: Because the handshake material lives in the client bundle and the local WSS endpoints accept external localhost connections, the effective trust boundary is *"any local process on the machine"*, not *"AcerSense UI only"*.
- **Cache staleness warning**: Cached JSON files (`C:\ProgramData\Acer\CC\settings.json`, `C:\ProgramData\Acer\QA\settings.json`) frequently lag behind live firmware state and should **never** be treated as authoritative. Likewise, `FunctionQuery` responses act as schema/example catalogs rather than live runtime values.

---

## 3. Direct Battery Control (`root\WMI:BatteryControl`)

- **WMI Class**: `\\.\root\WMI:BatteryControl`
- **ACPI-WMI GUID**: `{79772EC5-04B1-4BFD-843C-61E7F77B6CC9}`
- **Description**: `Class used to control smart battery, Version 2.88`
- **Exported Methods**:
  - `19` `GetBattInfoInterface`
  - `20` `GetBatteryHealthControlStatus`
  - `21` `SetBatteryHealthControl`
  - `22` `GetBatteryFunctionData`
  - `23` `SetBatteryFunctionData`

This matches the same ACPI-WMI GUID and method IDs documented by the Linux `acer-wmi-battery` kernel driver across **Swift, Aspire, TravelMate, Nitro, and Predator** laptops.

### Confirmed Call Signatures

#### Read Charge Limit — `GetBatteryHealthControlStatus`
- **Inputs**:
  - `uBatteryNo` (`uint8` / `VT_UI1`) = `1`
  - `uFunctionQuery` (`uint8` / `VT_UI1`) = `1`
  - `uReserved` (`uint8[2]` / `VT_ARRAY | VT_UI1`) = `[0, 0]`
- **Outputs**:
  - `uFunctionStatus` (`uint8[]`): index `0` is `1` for **80% Charge Limit (Health Mode ON)**, `0` for **100% Full Charge (Health Mode OFF)**.

#### Write Charge Limit — `SetBatteryHealthControl`
- **Inputs**:
  - `uBatteryNo` (`uint8` / `VT_UI1`) = `1`
  - `uFunctionMask` (`uint8` / `VT_UI1`) = `1`
  - `uFunctionStatus` (`uint8` / `VT_UI1`) = `1` (80%) or `0` (100%)
  - `uReservedIn` (`uint8[5]` / `VT_ARRAY | VT_UI1`) = `[0, 0, 0, 0, 0]`
- **Verification**: Wait ~250 ms and call `GetBatteryHealthControlStatus` to verify persistence.

> **Note**: Enabling 80% mode prevents charging above 80%; it does not actively discharge a battery that is already above 80%.  
> **Privilege note**: Medium-integrity user processes receive `0x80041003` (`WBEM_E_ACCESS_DENIED`). Elevation (Administrator or `SYSTEM`) is required.

---

## 4. Direct Thermal / Operating Mode Control (`root\WMI:APGeAction`)

### 4.1 Discovering the Real Write Path
Static string inspection of `AcerQAAgent.exe` initially suggested `AcerHID2025` (`160,00,160,01,00,01,0{mode},00,00`) might be the sole mode path on non-gaming models. However, live native hooking of `fastprox.dll!CWbemInstance::Put` on property `"uiInput"` during real mode switches proved the actual working write path on `SFG16-71`:

```text
AcerQAAgent -> fastprox.dll!CWbemInstance::Put("uiInput") -> root\WMI:APGeAction.SetFunction
```

### 4.2 Confirmed Mode Mapping Table

| Mode | `SetFunction(uiInput: uint64)` | `GetFunction(uiInput: uint32 = 7)` → `uiOutput` | WSS Enum | Cached `FanStatus` |
|---|---:|---:|---:|---:|
| **Normal** | `0x0000_0007` (`7`) | `0x0006_0000` | `1` | `0` |
| **Silent** | `0x0002_0007` (`131079`) | `0x0006_0200` | `0` | `2` |
| **Performance** | `0x0003_0007` (`196615`) | `0x0006_0300` | `2` | `3` |

Implementation details:
1. **Two incompatible numbering schemes exist inside Acer's stack**: the WebSocket API uses `0/1/2` (`Silent/Normal/Performance`), whereas the firmware/cached `FanStatus` byte uses `2/0/3` (`Silent=2, Normal=0, Performance=3`) packed into bits `16..23` on write (`(id << 16) | 7`) and bits `8..15` on readback (`0x0006_0000 | (id << 8)`).
2. **COM Automation VARIANT types**: Under raw Windows COM WMI (`IWbemClassObject::Put`), `CIM_UINT32` (`GetFunction.uiInput`) must be passed as `VT_I4`, whereas `CIM_UINT64` (`SetFunction.uiInput`) must be passed as a decimal string `VT_BSTR` (e.g., `"131079"`).
3. **Read-only detection**: `GetFunction(7)` must return exactly `0x0006_0000`, `0x0006_0200` or `0x0006_0300` for automatic mode writes. A matching prefix alone does not qualify. Launch Manager has additional restrictions (4.3).

### 4.3 Initialization beyond the selector: Launch Manager

On AC with the `Swift SFG16-71` BIOS `V1.14`, **the readback in 4.2 does not identify the active fan curve**. Both AcerQAAgent 1.4.38 and 1.4.50 implement `SetLaunchManager` separately from `SetFanStatus`. The `APGeAction.SetFunction` inputs are `0x0001_01FF_FFFF_FF01` (on) and `0x0001_00FF_FFFF_FF01` (off). The application mask selects only Launch Manager. This is not the unadvertised profile `0x0001_0007`.

With the OEM agents stopped and Performance held constant, toggling the flag changed both fan speeds. **This flag also affects power**: in a separate eight-thread test, CPU package power went from 34.98 to 39.16 and back to 35.00 W as the flag went off → on → off. AcerLight enables it only on eligible AC mode writes and offers `fan release` to clear it. See the [UI → agent → BIOS trace and tachometer data (KO)](THERMAL_MODE_VERIFICATION.ko.md).

---

## 5. Acer Service Stack & Minimal Runtime Findings

The OEM base kernel anchor is `ACPI\1025165F` (`\_SB.PC00.AEVD`, service `AcerApplicationBaseDriver_Device`). Above it sit multiple user-mode services:

| Service | Needed for Direct WMI (`BatteryControl` / `APGeAction`)? | Notes |
|---|---|---|
| `AcerSense.exe` (UWP/Electron) | **No** | Pure frontend + local MQTT broker |
| `AcerQAAgentSvis` | **No** | Local WSS broker (`5141`) and Launch Manager initialization (4.3) |
| `AcerCCAgentSvis` | **No** | Local WSS broker (`4343`) |
| `AcerDIAgentSvis` | **No** | Device Info WSS broker (`4449`) |
| `AcerServiceSvc` / `AcerEZSvc` / `AcerDeviceEnablingServiceV2` | **No** | Auxiliary OEM brokers |
| `ASMSvc` (`AcerSystemCentralService`, `AcerSysMonitorService`, `AcerSysHardwareService`) | **Optional** (not needed for WMI register read/write; only needed if you rely on stock OEM monitor/telemetry services) | Hosts TCP `46753`, TLS `::46760`, and hardware named pipe |

---

## 6. System Monitor Named Pipe Telemetry (`ASMSvc`)

Probing `\\.\pipe\systemmonitoring_hardware_service_` (owned by `AcerSysHardwareService.exe`) revealed a binary request framing:

- Request header: `[cmd_u16_le][0x01][payload_len_u32_le][payload...]`
- Health telemetry command `0x0007` with packed `u32` `(group | (sensor_id << 8))` returned stable live temperatures on `SFG16-71`:
  - `group 1, id 1` → **CPU temperature (°C)**
  - `group 1, id 3` → **GPU temperature (°C)**
  - `group 1, id 7` → **System / chassis temperature (°C)**
- **Negative finding**: Sweeping `group 2` through `id 255` returned all zeros. No usable fan RPM counter was exposed via the `0x07` hardware pipe on `SFG16-71`.

---

## 7. ACPI / DSDT AML Firmware Findings

Disassembling the live ACPI DSDT (`DSDT_ACRSYS_ACRPRDCT_00000002`) confirmed the firmware contains genuine low-level thermal and EC mailbox primitives beneath the sanitized user-mode stack:

- `WMID.FEBC` + `Notify(WMID, 0xBC)` is **event notification plumbing** (lid, adapter, brightness, hotkey events), not a direct fan-duty write path.
- `OperationRegion (ERAM, EmbeddedControl, Zero, 0xFF)` and `OperationRegion (CCLK, SystemIO, 0x1810, 0x04)` (`DUTY`, `THEN`, `FTT`, `TSTS`).
- Thermal/fan AML symbols recovered: `FANG`, `FANW`, `CLCK`, `ITHR`, `TTHR`, `TTHM`, `THTL`, `TFCT`, `TCPU`, `SEN2`, `SEN3`.
- EC mailbox methods (`EIDR` / `EIDW` / `ERCD`):
  - `ERRD` read buffer: `[0xB0, reg]`
  - `ERWT` write buffer: `[0xB1, reg, val]`
  - Routed through a `SystemMemory` mailbox at `0xFE0B0800` (`ECCD`, `ECTB`, `ECTE`, `ECMD`).

---

## 8. Negative Results & Dead Ends (Why No Arbitrary Fan Curve Is Shipped)

In the interest of engineering honesty and saving future researchers time, here are the paths tested on `SFG16-71` that did **not** yield safe, verified arbitrary PWM fan curve control:

1. **No RPM feedback via WMI or the pipe**: Neither the `0x07` pipe nor `AcerGamingFunction` exposed live fan speeds. Later [cross-over measurements](THERMAL_MODE_VERIFICATION.ko.md) on the SFG16-71 V1.14 found two EC tachometers (`C1FR`/`G1FR`) using a separate diagnostic driver. This does not establish a safe PWM write path. AcerLight itself does not access the EC directly.
2. **`AcerGamingFunction` WMI (Method IDs 14–19) appears stubbed/unresponsive on non-gaming Swift**:
   - Methods exist in WMI metadata (`SetGamingFanBehavior`, `GetGamingFanBehavior`, `SetGamingFanSpeed`, `GetGamingFanSpeed`, `SetGamingFanTable`, `GetGamingFanTable`), but getter return values (`1` or `2`) never changed across `Silent / Normal / Performance` switches, and simple setter probes did not produce verified RPM/duty changes.
3. **Named-pipe command `0x18` misattribution corrected**:
   - Earlier experiments labeled pipe command `0x18` as `SetFanTable`, and calling pipe resets before `APGeAction` writes caused timeouts when `ASMSvc` wasn't responding. Subsequent analysis determined `0x18` routes through `SetGamingProfile` semantics rather than a verified raw PWM curve table.
4. **Direct user-mode ACPI evaluation blocked**:
   - `IOCTL_ACPI_EVAL_METHOD` against `\Device\...` / `\\.\ACPI_ROOT_OBJECT` returned `ERROR_ACCESS_DENIED` (`5`) even from an elevated Administrator process.
5. **Unproven raw kernel/MMIO routes avoided**:
   - `\Device\DeviceApi\Dev\Query` returned framing errors (`50`, `87`, `1783`), and touching `\Device\PhysicalMemory` (`0xFE0B0800`) directly is unsafe for a general-purpose user utility.

**Conclusion**: For non-gaming Acer laptops like the Swift Go 16, **Direct WMI (`APGeAction` + `BatteryControl`)** is the cleanest, safest, and zero-bloat replacement for AcerSense — requiring no kernel drivers, no vulnerable WinRing0/physical-memory hacks, and zero OEM background agents.
