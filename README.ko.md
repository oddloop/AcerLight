# AcerLight

[English README](README.md) · [역공학 기술 노트 (KO)](docs/REVERSE_ENGINEERING.ko.md) · [Reverse Engineering Notes (EN)](docs/REVERSE_ENGINEERING.md)

> Acer 노트북 사용자를 위한 비공식 오픈소스 Windows 유틸리티입니다. Acer Inc.와 무관합니다.

무거운 **AcerSense / Acer Care Center / Quick Access**와 백그라운드 에이전트 서비스를 띄우지 않고, Windows ACPI-WMI(`root\WMI`)에 직접 통신해 **80% / 100% 배터리 충전 제한**과 **Silent / Normal / Performance 동작 모드**를 제어하는 초경량 Windows 10/11 트레이·CLI 유틸리티입니다.

외부 크레이트 없이 **Pure Rust + Win32 FFI + Native COM WMI**(`IWbemLocator` / `IWbemServices` / `IWbemClassObject`)만으로 작성했으며, 별도 런타임 없이 단일 실행 파일(**~310 KB**, 백그라운드 폴링 **0%**, 유휴 CPU `0.00%`, 유휴 워킹셋 `0.07 MB` — Acer Swift Go 16 OLED 실측)로 동작합니다.

---

## 다운로드

[GitHub Releases](https://github.com/oddloop/AcerLight/releases/latest)에서 최신 단일 실행 파일 `AcerLight.exe`(Windows x64)를 받아 바로 실행할 수 있습니다. 별도 설치나 런타임이 필요하지 않습니다.

---

## 왜 AcerLight인가?

배터리 80% 충전 제한과 팬/동작 모드 전환 단 두 가지를 쓰기 위해, Acer 노트북은 기본적으로 무거운 Electron 기반 `AcerSense` 앱과 여러 `LocalSystem` 상주 서비스(`AcerQAAgent`, `AcerCCAgent`, `AcerDIAgent`, `AcerServiceSvc`, `AcerEZSvc`, `AcerDeviceEnablingServiceV2`)를 함께 돌립니다.

**AcerLight**는 이 계층을 모두 우회해 펌웨어의 ACPI-WMI 인터페이스를 직접 호출합니다.
- **`root\WMI:BatteryControl`** (`{79772EC5-04B1-4BFD-843C-61E7F77B6CC9}`) — 80% / 100% 충전 상한 (Swift · Aspire · TravelMate · Nitro · Predator 라인업 전반 공통 규격)
- **`root\WMI:APGeAction`** — `Normal`(`0x0000_0007`), `Silent`(`0x0002_0007`), `Performance`(`0x0003_0007`) 쓰기 + 리드백 검증(`0x60000` / `0x60200` / `0x60300`)

---

## 주요 기능

- **제로 의존성 초경량 네이티브**: 단일 **~310 KB** 실행 파일. 외부 Rust 크레이트 0개, .NET/Electron 런타임 불필요, 취약한 커널 드라이버(WinRing0 등) 미사용.
- **백그라운드 센서 폴링 0%**: 트레이 메뉴를 열거나 명령을 실행할 때만 즉시 하드웨어 상태를 조회합니다. Windows **EcoQoS** + 유휴 워킹셋 정리가 자동 적용되어 유휴 시 CPU `0.00%`, 워킹셋 `0.07 MB`(`Private Bytes ~2.3 MB`)를 유지합니다.
- **2단계 안전 자가 진단 (임의 쓰기 0회)**:
  - **1단계 (자동·읽기 전용)**: 실행 시 하드웨어에 단 한 바이트도 쓰지 않고 `BatteryControl`과 `APGeAction.GetFunction(7)` 시그니처를 진단합니다.
    - `BatteryControl`이 `0` 또는 `1`을 반환하면 **80% / 100% 충전 제한 자동 활성화** (팬 구조가 다른 Nitro/Predator에서도 충전 제한만 단독 정상 동작).
    - `APGeAction.GetFunction(7)`이 고유 동작 모드 시그니처(`0x60000` / `0x60200` / `0x60300`)를 반환하면 **미확인 Acer 기종에서도 Silent / Normal / Performance 자동 활성화**.
    - 지원하지 않거나 알 수 없는 값이 나오면 해당 기능만 안전하게 읽기 전용으로 잠급니다.
  - **2단계 (수동 라운드트립 자가 테스트)**: `AcerLight.exe self-test --confirm-write`를 명시 실행하면 현재 모드를 백업한 뒤 다른 모드 쓰기 → 리드백 검증 → 원래 모드 자동 복구까지 한 번에 확인합니다.
- **1클릭 트레이 메뉴**: 트레이 아이콘 좌/우클릭 시 서브메뉴 없이 바로 전환(`Normal`, `Silent`, `Performance`, `Charge Limit 80%`, `Full Charge 100%`), `Copy Diagnostics` 원클릭 복사, 탐색기 재시작 시 트레이 자동 복구(`TaskbarCreated`) 지원.
- **무-UAC 자동 시작 & 부팅 시 1회 모드 적용 (작업 스케줄러)**:
  - **Start with Windows**: `HighestAvailable` + 배터리 전원 허용 로그온 작업(`AcerLight_Tray`)을 등록해 로그인 시 UAC 창 없이 조용히 시작합니다.
  - **Boot Mode**: `SYSTEM` 1회성 작업(`AcerLight_BootMode`)으로 부팅·로그온 시 WMI 준비를 최대 120초까지 기다렸다가 지정 모드를 1회 적용하고 즉시 종료합니다(상주 프로세스 없음).
- **스크립트 가능한 CLI 통합**: `probe`, `status [--json]`, `mode get|set`, `charge get|set`, `self-test --confirm-write`, `boot-apply`, `startup`.

---

## 호환성 및 검증 현황

| 기능 | WMI 경로 | 상태 |
|---|---|---|
| **배터리 충전 상한 (80% / 100%)** | `root\WMI:BatteryControl` | **Acer Swift Go 16 OLED (`SFG16-71`)** 실기 검증 완료; Swift·Aspire·TravelMate·Nitro·Predator 공통 GUID 기반으로 읽기 전용 탐지 시 자동 활성화 |
| **동작/팬 모드 (`Silent / Normal / Performance`)** | `root\WMI:APGeAction` | **Acer Swift Go 16 OLED (`SFG16-71`)** 실기 검증 완료; `APGeAction.GetFunction(7)`이 `0x60000 / 0x60200 / 0x60300`을 반환하는 타 기종 자동 활성화 |
| **임의 PWM 팬 커브 / RPM 읽기** | — | **미포함** ([역공학 기술 노트](docs/REVERSE_ENGINEERING.ko.md#8-음성-결과-및-실패-경로-임의-팬-커브를-넣지-않은-이유) 참고) |

> **다른 Acer 노트북을 사용 중이신가요?** 관리자 PowerShell에서 `.\AcerLight.exe probe | Out-Host` (100% 읽기 전용)를 실행하거나 트레이 메뉴의 **Copy Diagnostics** 결과를 Issue로 공유해 주시면 호환 모델 표를 확장할 수 있습니다.

---

## 사용 방법

### 트레이 모드
`AcerLight.exe`를 더블클릭하면 관리자 권한(UAC)으로 실행되어 시스템 트레이에 상주합니다.  
트레이 메뉴에서 **Start with Windows**를 켜면 다음 로그인부터 UAC 팝업 없이 자동 실행됩니다.

### CLI 모드 (관리자 PowerShell / 터미널)

> **팁**: 트레이 실행·작업 스케줄러 실행 시 검은 콘솔 창이 깜빡이지 않도록 GUI 서브시스템으로 빌드되어 있습니다. PowerShell에서 출력을 동기적으로 바로 보려면 `| Out-Host`를 붙여 실행하세요.

```powershell
# 읽기 전용 하드웨어 및 WMI 호환성 진단
.\AcerLight.exe probe | Out-Host

# 현재 상태 조회 (텍스트 / JSON)
.\AcerLight.exe status | Out-Host
.\AcerLight.exe status --json | Out-Host

# 동작 모드 조회 / 변경 (쓰기 후 리드백 검증)
.\AcerLight.exe mode get | Out-Host
.\AcerLight.exe mode set silent | Out-Host
.\AcerLight.exe mode set normal | Out-Host
.\AcerLight.exe mode set performance | Out-Host

# 배터리 충전 상한 조회 / 변경 (쓰기 후 리드백 검증)
.\AcerLight.exe charge get | Out-Host
.\AcerLight.exe charge set 80 | Out-Host
.\AcerLight.exe charge set 100 | Out-Host

# 수동 라운드트립 자가 테스트 (다른 모드 쓰기 -> 리드백 검증 -> 원상 복구)
.\AcerLight.exe self-test --confirm-write | Out-Host

# 무-UAC 작업 스케줄러 자동 실행 관리
.\AcerLight.exe startup tray on | Out-Host
.\AcerLight.exe startup boot-mode normal | Out-Host
.\AcerLight.exe startup boot-mode off | Out-Host
```

활동 로그는 실행 파일 옆이 아닌 `%LOCALAPPDATA%\AcerLight\activity.log` (`SYSTEM` 부팅 작업은 `%ProgramData%\AcerLight\boot.log`)에만 기록됩니다.

---

## 역공학 기술 노트

AcerSense 5.0의 Electron/MQTT/WebSocket 구조, `fastprox.dll` WMI 호출 추적, `ASMSvc` 온도 파이프, ACPI DSDT 펌웨어 분석, 그리고 **실패·음성 결과까지 모두 정리한 기술 문서**를 함께 수록했습니다.

- 한국어: [docs/REVERSE_ENGINEERING.ko.md](docs/REVERSE_ENGINEERING.ko.md)
- English: [docs/REVERSE_ENGINEERING.md](docs/REVERSE_ENGINEERING.md)

---

## 빌드 및 테스트

Windows 10/11, Rust(MSVC 툴체인), Windows 10/11 SDK(`rc.exe`)가 필요합니다. 외부 크레이트를 내려받지 않습니다.

```powershell
# 단위 + 라이브 COM/WMI ABI 테스트 및 릴리스 EXE 빌드
.\build.ps1 -Test

# 또는 Cargo 직접 실행
cargo test
cargo build --release
```

생성 경로: `target\release\AcerLight.exe`

---

## 라이선스

[MIT](LICENSE)
