# AcerSense 5.0 & Direct WMI 역공학 기술 노트

> **조사 대상**: **Acer Swift Go 16 OLED (`SFG16-71`, Intel 13세대)** / Windows 11  
> **목적**: **배터리 충전 상한(80% / 100%)**과 **열/동작 모드(`Silent / Normal / Performance`)**의 실제 하드웨어 제어 경로를 규명하고, 무거운 UI 계층을 걷어낸 직접 제어 방식과 함께 **실패·미해독 경로까지 정직하게 기록**합니다.

---

## 1. 핵심 요약

`AcerSense 5.0`은 단순한 Windows 설정 UI가 아닙니다. 배터리 80% 제한이나 `Silent` 모드 전환 하나를 누를 때도 기본적으로 **4개 계층**을 거칩니다.

```text
AcerSense Electron/Angular UI
  ├─► wss://localhost:15150/mqtt    (앱 내부 DDSC 브로커)
  ├─► wss://localhost:5141          (AcerQAAgent.exe  -> Quick Access / 동작 모드)
  ├─► wss://localhost:4343          (AcerCCAgent.exe  -> Care Center / 배터리 보호)
  ├─► wss://localhost:4449          (AcerDIAgent.exe  -> Device Info)
  └─► TLS ::46760 / TCP 46753       (ASMSvc / AcerSysMonitorService / AcerSysHardwareService)
        └─► Windows ACPI-WMI (root\WMI) / OEM HID / Embedded Controller (EC)
```

에이전트 서비스의 `fastprox.dll` (`IWbemClassObject::Put`) 호출을 추적하고 로컬 ACPI-WMI 클래스를 분석한 결과, **핵심 기능 2가지는 Electron UI와 QA/CC/DI 서비스를 모두 우회해 Direct WMI로 직접 제어**할 수 있음을 검증했습니다.

| 제어 항목 | 검증된 직접 경로 | 네임스페이스 / 메서드 | 필요 권한 |
|---|---|---|---|
| **배터리 충전 상한 (80% / 100%)** | `BatteryControl` WMI | `root\WMI:BatteryControl` · `GetBatteryHealthControlStatus` (ID 20) / `SetBatteryHealthControl` (ID 21) | 관리자 / `SYSTEM` |
| **동작 / 팬 모드 (`Silent / Normal / Performance`)** | `APGeAction` WMI | `root\WMI:APGeAction` · `GetFunction` (ID 2) / `SetFunction` (ID 1) | 관리자 / `SYSTEM` |

---

## 2. AcerSense 다계층 IPC 구조

### 2.1 앱 내부 MQTT 버스 (`15150`)
`AcerSense.exe`는 Electron/Angular 프론트엔드와 네이티브 애드온(`xsense_native.node`)을 내장하고 `wss://localhost:15150/mqtt` 브로커를 띄웁니다.
- 주요 카테고리: `PWARuntime`, `XSenseApp`, `XSenseService`
- 토픽 패턴: `call_<category>`, `reply_<category>`, `broadcast_<category>`
- **결론**: `15150` 포트는 앱 내부 통신용이며 펌웨어 제어 종단점이 아닙니다.

### 2.2 로컬 에이전트 WebSocket (`5141`, `4343`, `4449`)
프론트엔드는 `LocalSystem` 권한으로 상주하는 3개 에이전트 서비스에 직접 WebSocket을 엽니다.

| 포트 | 서비스 실행 파일 | 역할 | 주요 명령 |
|---|---|---|---|
| `5141` | `AcerQAAgent.exe` | Quick Access / 동작 모드 | `SystemUsageControl`, `SystemUsageModes`, `SystemUsageModeCapability` |
| `4343` | `AcerCCAgent.exe` | Care Center / 배터리 건강 | `BatteryHealthy`, `BatteryInformation`, `BatteryAdaptiveCharging`, `BatteryBoundary` |
| `4449` | `AcerDIAgent.exe` | 장치 / SMBIOS 정보 | 시스템·스토리지·BIOS 조회 |

#### 프로토콜 및 신뢰 경계 메모
- JSON 패킷의 `PacketType`: `1`(인증), `2`(요청), `3`(응답), `9`(오류).
- 인증 핸드셰이크는 프론트엔드 번들에 정적으로 포함된 AES-128-ECB 챌린지/응답 방식입니다.
- **보안 경계 소견**: 인증 재료가 렌더러 번들에 정적 내장되어 있고 로컬 외부 클라이언트의 접속을 허용하므로, 실질적 신뢰 경계는 "AcerSense UI 전용"이 아니라 "로컬 머신 프로세스" 수준입니다.
- **캐시 파일 주의**: `C:\ProgramData\Acer\CC\settings.json`과 `QA\settings.json`은 실제 펌웨어 상태와 어긋나는 경우가 많아 신뢰할 수 없으며, `FunctionQuery` 역시 실시간 상태가 아닌 스키마/예제 카탈로그입니다.

---

## 3. Direct 배터리 충전 상한 (`root\WMI:BatteryControl`)

- **WMI 클래스**: `\\.\root\WMI:BatteryControl`
- **ACPI-WMI GUID**: `{79772EC5-04B1-4BFD-843C-61E7F77B6CC9}`
- **메서드 ID**:
  - `19` `GetBattInfoInterface`
  - `20` `GetBatteryHealthControlStatus`
  - `21` `SetBatteryHealthControl`
  - `22` `GetBatteryFunctionData`
  - `23` `SetBatteryFunctionData`

이 GUID와 메서드 ID는 Linux `acer-wmi-battery` 커널 드라이버와 완전히 동일하며, **Swift · Aspire · TravelMate · Nitro · Predator** 등 Acer 노트북 라인업 전반에 걸쳐 폭넓게 공유되는 표준 인터페이스입니다.

### 검증된 호출 규격

#### 충전 상한 읽기 — `GetBatteryHealthControlStatus`
- **입력**: `uBatteryNo = 1` (`uint8` / `VT_UI1`), `uFunctionQuery = 1` (`uint8` / `VT_UI1`), `uReserved = [0, 0]` (`uint8[2]` / `VT_ARRAY | VT_UI1`)
- **출력**: `uFunctionStatus[0]`이 `1`이면 **80% 충전 제한 ON**, `0`이면 **100% 완충 모드**.

#### 충전 상한 쓰기 — `SetBatteryHealthControl`
- **입력**: `uBatteryNo = 1`, `uFunctionMask = 1`, `uFunctionStatus = 1`(80%) 또는 `0`(100%), `uReservedIn = [0, 0, 0, 0, 0]` (`uint8[5]`)
- **검증**: 약 250 ms 대기 후 `GetBatteryHealthControlStatus`를 다시 읽어 적용 여부를 확인합니다.

> **참고**: 이미 80%를 초과해 충전된 배터리를 강제로 방전시키지는 않으며, 80% 이하로 내려간 뒤 재충전 시 80%에서 충전을 멈춥니다. 일반 사용자 권한에서는 `0x80041003 (WBEM_E_ACCESS_DENIED)`이 반환되므로 관리자 권한이 필요합니다.

---

## 4. Direct 열/동작 모드 제어 (`root\WMI:APGeAction`)

### 4.1 실제 쓰기 경로 규명
`AcerQAAgent.exe` 정적 문자열에서는 `AcerHID2025` (`160,00,160,01,00,01,0{mode},00,00`)가 먼저 눈에 띄었지만, 실제 모드 전환 시 `fastprox.dll!CWbemInstance::Put("uiInput")`를 네이티브 후킹해 추적한 결과 `SFG16-71`의 실제 동작 경로는 다음과 같았습니다.

```text
AcerQAAgent -> fastprox.dll!CWbemInstance::Put("uiInput") -> root\WMI:APGeAction.SetFunction
```

### 4.2 확정된 모드 매핑표

| 모드 | `SetFunction(uiInput: uint64)` | `GetFunction(uiInput: uint32 = 7)` → `uiOutput` | WSS 열거형 | 캐시 `FanStatus` |
|---|---:|---:|---:|---:|
| **Normal** | `0x0000_0007` (`7`) | `0x0006_0000` | `1` | `0` |
| **Silent** | `0x0002_0007` (`131079`) | `0x0006_0200` | `0` | `2` |
| **Performance** | `0x0003_0007` (`196615`) | `0x0006_0300` | `2` | `3` |

구현 시 주의할 3가지 포인트:
1. **이중 번호 체계 주의**: WebSocket API는 `Silent=0 / Normal=1 / Performance=2`이지만, 실제 펌웨어 선택자 바이트는 `Normal=0 / Silent=2 / Performance=3`으로 쓰기(`(id << 16) | 7`)와 읽기(`0x0006_0000 | (id << 8)`)에 패킹됩니다.
2. **네이티브 COM `VARIANT` 규칙**: `IWbemClassObject::Put` 호출 시 `CIM_UINT32` (`GetFunction.uiInput`)는 `VT_I4`로, `CIM_UINT64` (`SetFunction.uiInput`)는 10진수 문자열 `VT_BSTR` (예: `"131079"`)로 전달해야 합니다.
3. **읽기 전용 진단**: `GetFunction(7)`의 결과가 `0x0006_0000`, `0x0006_0200`, `0x0006_0300` 중 하나와 정확히 일치해야 모드 쓰기를 자동 활성화합니다. 접두부만 같은 값은 제외합니다. Launch Manager에는 별도 조건이 있습니다(4.3절).

### 4.3 모드 번호 외에 필요한 초기화: Launch Manager

`Swift SFG16-71` BIOS `V1.14`의 AC 실험에서 **4.2의 리드백만으로는 실제 팬 곡선을 확인할 수 없었습니다**. `AcerQAAgent` 1.4.38과 1.4.50은 `SetFanStatus`와 별개로 `SetLaunchManager`를 구현합니다. `APGeAction.SetFunction` 입력은 ON `0x0001_01FF_FFFF_FF01`, OFF `0x0001_00FF_FFFF_FF01`입니다. `app_mask=1`은 Launch Manager 상태만 지정합니다. 미지원 프로필 `0x0001_0007`과는 무관합니다.

정품 서비스 없이 Performance에서 LM만 바꿔도 두 팬의 속도가 달라졌습니다. 별도 8스레드 시험에서는 LM을 끄고 켰다가 다시 끄면 CPU 패키지 전력이 34.98 → 39.16 → 35.00 W로 바뀌었습니다. **팬 전용 설정은 아닙니다.** AcerLight는 확인된 기기에서 AC 모드 적용 시에만 이를 켜고, `fan release`로 해제할 수 있습니다. [공식 UI → 서비스 → BIOS 변환과 실측](THERMAL_MODE_VERIFICATION.ko.md)을 참고하세요.

---

## 5. Acer 서비스 의존성 정리

커널 루트 드라이버는 `ACPI\1025165F` (`\_SB.PC00.AEVD`, `AcerApplicationBaseDriver_Device`)이며, 상위 사용자 모드 서비스 의존성은 다음과 같습니다.

| 서비스 | Direct WMI 제어 필수 여부 | 비고 |
|---|---|---|
| `AcerSense.exe` | **불필요** | Electron UI + 내부 MQTT 브로커 |
| `AcerQAAgentSvis` | **불필요** | `5141` WSS 브로커 및 Launch Manager 초기화(4.3) |
| `AcerCCAgentSvis` | **불필요** | `4343` WSS 브로커 |
| `AcerDIAgentSvis` | **불필요** | `4449` 장치 정보 브로커 |
| `AcerServiceSvc` / `AcerEZSvc` / `AcerDeviceEnablingServiceV2` | **불필요** | 보조 OEM 브로커 |
| `ASMSvc` (`AcerSystemCentralService` / `Monitor` / `Hardware`) | **선택** (Direct WMI 읽기/쓰기 자체에는 불필요) | TCP `46753`, TLS `::46760`, 하드웨어 파이프 제공 |

---

## 6. 시스템 모니터 Named Pipe 텔레메트리 (`ASMSvc`)

`\\.\pipe\systemmonitoring_hardware_service_` (`AcerSysHardwareService.exe`) 프로빙 결과:
- 프레임 구조: `[cmd_u16_le][0x01][payload_len_u32_le][payload...]`
- 명령 `0x0007` + 패킹된 `u32` `(group | (sensor_id << 8))`로 실시간 온도 읽기 확인:
  - `group 1, id 1` → **CPU 온도 (°C)**
  - `group 1, id 3` → **GPU 온도 (°C)**
  - `group 1, id 7` → **시스템/섀시 온도 (°C)**
- **음성 결과**: `group 2`를 `id 255`까지 전수 스캔해도 모두 `0`이었으며, `SFG16-71`의 `0x07` 파이프에서는 사용 가능한 팬 RPM 카운터가 노출되지 않았습니다.

---

## 7. ACPI / DSDT AML 펌웨어 분석

라이브 ACPI DSDT (`DSDT_ACRSYS_ACRPRDCT_00000002`) 역어셈블 결과, 펌웨어 하부에는 실제 저수준 열/EC 메일박스 구조가 존재합니다.

- `WMID.FEBC` + `Notify(WMID, 0xBC)`는 덮개·어댑터·밝기·단축키 등의 **이벤트 알림용 블록**이며 직접 팬 듀티 쓰기 경로가 아닙니다.
- `OperationRegion (ERAM, EmbeddedControl, Zero, 0xFF)` 및 `OperationRegion (CCLK, SystemIO, 0x1810, 0x04)` (`DUTY`, `THEN`, `FTT`, `TSTS`) 확인.
- 펌웨어 심볼: `FANG`, `FANW`, `CLCK`, `ITHR`, `TTHR`, `TTHM`, `THTL`, `TFCT`, `TCPU`, `SEN2`, `SEN3`.
- EC 메일박스(`EIDR`/`EIDW`/`ERCD`): 읽기 버퍼 `ERRD = [0xB0, reg]`, 쓰기 버퍼 `ERWT = [0xB1, reg, val]`, `SystemMemory` 주소 `0xFE0B0800` (`ECCD`, `ECTB`, `ECTE`, `ECMD`) 경유.

---

## 8. 음성 결과 및 실패 경로 (임의 팬 커브를 넣지 않은 이유)

후속 연구자의 시간 낭비를 막고 과장 없는 오픈소스 신뢰도를 유지하기 위해, `SFG16-71`에서 검증에 실패했거나 막힌 경로를 모두 투명하게 공개합니다.

1. **WMI·파이프에 RPM 피드백 없음**: `0x07` 파이프와 `AcerGamingFunction` 게터에서는 읽을 수 없었습니다. 이후 `SFG16-71` V1.14에서 별도 진단용 드라이버로 EC `C1FR`/`G1FR` 두 채널의 회전수를 확인했습니다([교차 실험](THERMAL_MODE_VERIFICATION.ko.md)). 이는 RPM을 읽는 경로이지 안전한 PWM 쓰기 경로가 아니며 AcerLight 자체는 EC를 직접 건드리지 않습니다.
2. **`AcerGamingFunction` WMI (ID 14–19) 사실상 스텁 동작**: WMI 스키마에는 `SetGamingFanBehavior`/`Speed`/`Table` 메서드가 노출되지만, 모드 전환 시 게터 반환값(`1` 또는 `2`)이 변하지 않았고 단순 쓰기 실험에서도 검증 가능한 RPM/듀티 변화가 확인되지 않았습니다.
3. **파이프 `0x18` 오판 정정**: 초기 실험에서 `SetFanTable`로 추정했던 파이프 `0x18`은 후속 분석에서 `SetGamingProfile` 경로로 판정되었으며, `APGeAction` 호출 전 파이프 리셋을 섞을 경우 `ASMSvc` 환경에 따라 타임아웃 실패를 유발했습니다.
4. **사용자 모드 직접 ACPI 평가 차단**: `IOCTL_ACPI_EVAL_METHOD`는 관리자 권한에서도 `ERROR_ACCESS_DENIED (5)`로 거부되었습니다.
5. **위험한 물리 메모리/커널 해킹 배제**: `\Device\DeviceApi\Dev\Query` 프레이밍 미해독 및 `\Device\PhysicalMemory` (`0xFE0B0800`) 직접 접근은 일반 사용자용 도구에 안전하지 않으므로 채택하지 않았습니다.

**결론**: Swift Go 16 같은 비게이밍 Acer 노트북에서는 취약한 커널 드라이버나 무거운 OEM 서비스 없이 **Direct WMI(`APGeAction` + `BatteryControl`)**로 동작 모드와 80% 충전 제한을 제어하는 것이 가장 안전하고 깔끔한 해답입니다.
