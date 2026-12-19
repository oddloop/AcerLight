# AcerLight

[English README](README.md) · [역공학 기술 노트 (KO)](docs/REVERSE_ENGINEERING.ko.md) · [Reverse Engineering Notes (EN)](docs/REVERSE_ENGINEERING.md)

> Acer 노트북 사용자를 위한 비공식 오픈소스 Windows 유틸리티입니다. Acer Inc.와 무관합니다.

AcerSense, Acer Care Center, Quick Access와 백그라운드 에이전트 서비스 없이 Windows ACPI-WMI(`root\WMI`)를 직접 호출해 **80% / 100% 배터리 충전 제한**과 **Silent / Normal / Performance 동작 모드**를 제어하는 Windows 10/11 트레이·CLI 도구입니다.

외부 크레이트 없이 Rust와 Win32/COM(`IWbemLocator` / `IWbemServices` / `ITaskService`)만으로 작성한 단일 실행 파일입니다 (~339 KB, 별도 런타임 불필요).

---

## 다운로드

[GitHub Releases](https://github.com/oddloop/AcerLight/releases/latest)에서 최신 단일 실행 파일 `AcerLight.exe`(Windows x64)를 받아 바로 실행할 수 있습니다. 별도 설치나 런타임이 필요하지 않습니다.

> **빌드 확인:** `.\AcerLight.exe --version | Out-Host` (`1.2.0` 이상) 및 `.\AcerLight.exe --help | Out-Host`에서 `auto <on|off|status>`, `fan release` 지원 여부를 확인할 수 있습니다.

---

## 왜 AcerLight인가?

배터리 80% 충전 제한과 팬/동작 모드 전환 단 두 가지를 쓰기 위해, Acer 노트북은 기본적으로 무거운 Electron 기반 `AcerSense` 앱과 여러 `LocalSystem` 상주 서비스(`AcerQAAgent`, `AcerCCAgent`, `AcerDIAgent`, `AcerServiceSvc`, `AcerEZSvc`, `AcerDeviceEnablingServiceV2`)를 함께 돌립니다.

**AcerLight**는 이 계층을 모두 우회해 펌웨어의 ACPI-WMI 인터페이스를 직접 호출합니다.
- **`root\WMI:BatteryControl`** (`{79772EC5-04B1-4BFD-843C-61E7F77B6CC9}`) — 80% / 100% 충전 상한 (Swift · Aspire · TravelMate · Nitro · Predator 라인업 전반 공통 규격)
- **`root\WMI:APGeAction`** — `Normal`(`0x0000_0007`), `Silent`(`0x0002_0007`), `Performance`(`0x0003_0007`) 쓰기 + 리드백 검증(`0x60000` / `0x60200` / `0x60300`)

---

## 주요 기능

- **단일 네이티브 실행 파일**: `.NET`, `Electron`, 별도 커널 드라이버 없이 약 339 KB 단일 `.exe`로 동작합니다.
- **온디맨드 비동기 조회 & 선택적 자동 전환(`Auto`)**:
  - 수동 모드에서는 백그라운드 폴링 없이 트레이 메뉴를 열거나 명령을 실행할 때만 단기 워커 스레드에서 상태를 읽습니다(Windows EcoQoS + 유휴 워킹셋 정리).
  - **`Auto (Normal <-> Performance)` 모드**: 트레이에서 켜면 별도 커널 드라이버 없이 Win32 `GetSystemTimes` + Intel IPF WMI(`EsifDeviceInformation`: 실시간 패키지 전력·CPU 온도)를 2초 주기로 경량 감시합니다(실측 CPU `~0.04%`, WS `~2.8 MB`).
    - 유휴·경부하에서는 **`Normal`** (`SFG16-71` V1.14 실측 `0 / 0 RPM` 완전 무소음)을 유지하고, AC 전원에서 지속 고부하(`CPU ≥ 35%` 또는 `PKG ≥ 25 W` 또는 `TCPU ≥ 78°C`, 4초 연속) 감지 시 자동으로 **`Performance`**로 승격합니다.
    - 부하 종료 후 안정화(`CPU ≤ 15%` · `PKG ≤ 15 W` · `TCPU ≤ 60°C`, 16초 연속) 또는 배터리(DC) 전환 시 자동으로 `Normal`로 복귀하며, 절전 복귀·AC 재연결 시 팬 매핑(`LM=1`)도 자동 동기화합니다.
- **2단계 안전 자가 진단 (임의 쓰기 0회)**:
  - **1단계 (자동·읽기 전용)**: 실행 시 하드웨어에 단 한 바이트도 쓰지 않고 `BatteryControl`과 `APGeAction.GetFunction(7)` 시그니처를 진단합니다.
    - `BatteryControl`이 `0` 또는 `1`을 반환하면 **80% / 100% 충전 제한 자동 활성화** (팬 구조가 다른 Nitro/Predator에서도 충전 제한만 단독 정상 동작).
    - `APGeAction.GetFunction(7)`이 고유 동작 모드 시그니처(`0x60000` / `0x60200` / `0x60300`)를 반환하면 **미확인 Acer 기종에서도 Silent / Normal / Performance 자동 활성화**.
    - 지원하지 않거나 알 수 없는 값이 나오면 해당 기능만 안전하게 읽기 전용으로 잠급니다.
  - **2단계 (수동 라운드트립 자가 테스트)**: `AcerLight.exe self-test --confirm-write`를 명시 실행하면 현재 모드를 백업한 뒤 다른 모드 쓰기 → 리드백 검증 → 원래 모드 자동 복구까지 한 번에 확인합니다.
- **1클릭 트레이 메뉴**: 트레이 아이콘 좌/우클릭 시 서브메뉴 없이 바로 전환(`Auto (Normal <-> Performance)`, `Normal`, `Silent`, `Performance`, `Charge Limit 80%`, `Full Charge 100%`), `Copy Diagnostics` 원클릭 복사, 탐색기 재시작 시 트레이 자동 복구(`TaskbarCreated`) 지원.
- **무-UAC 자동 시작 & 부팅 시 1회 모드 적용 (작업 스케줄러 COM API)**:
  - `schtasks.exe` 외부 프로세스나 임시 XML 파일 없이 Windows Task Scheduler 2.0 COM API(`ITaskService` / `ITaskFolder`)로 메모리에서 직접 작업을 등록·조회합니다.
  - 권한이 있는 예약 작업 등록 전 `Program Files` 경로, 리파스 포인트(심볼릭 링크) 여부, 관리자 전용 소유자·쓰기 ACL을 검증합니다. 다운로드·바탕화면 등 사용자 쓰기 가능 폴더에서 포터블로 실행한 경우에는 보호된 `%ProgramFiles%\AcerLight\AcerLight.exe`로 사본을 복사하고 ACL을 잠근 뒤 등록합니다.
  - **Start with Windows**: `HighestAvailable` + 배터리 전원 허용 로그온 작업(`AcerLight_Tray`)을 등록해 로그인 시 UAC 창 없이 조용히 시작합니다.
  - **Boot Mode**: `SYSTEM` 1회성 작업(`AcerLight_BootMode`)으로 각 WMI 시도마다 타임아웃을 두어 전체 `--wait` 제한(기본 120초) 안에 지정 모드를 1회 적용하고 즉시 종료합니다(상주 프로세스 없음).
- **스크립트 가능한 CLI 통합**: `probe`, `status [--json]`, `auto <on|off|status>`, `mode get|set`, `fan release`, `charge get|set`, `self-test --confirm-write`, `boot-apply`, `startup`.

---

## 호환성 및 검증 현황

| 기능 | WMI 경로 | 상태 |
|---|---|---|
| **배터리 충전 상한 (80% / 100%)** | `root\WMI:BatteryControl` | **Acer Swift Go 16 OLED (`SFG16-71`)** 실기 검증 완료; Swift·Aspire·TravelMate·Nitro·Predator 공통 GUID 기반으로 읽기 전용 탐지 시 자동 활성화 |
| **동작/팬 모드 (`Silent / Normal / Performance`)** | `root\WMI:APGeAction` | **Acer Swift Go 16 OLED (`SFG16-71`)** 실기 검증 완료; `APGeAction.GetFunction(7)`이 `0x60000 / 0x60200 / 0x60300`을 반환하는 타 기종 자동 활성화 |
| **임의 PWM 팬 커브 / RPM 읽기** | — | **미포함** ([역공학 기술 노트](docs/REVERSE_ENGINEERING.ko.md#8-음성-결과-및-실패-경로-임의-팬-커브를-넣지-않은-이유) 참고) |

> **다른 Acer 노트북을 사용 중이신가요?** 관리자 PowerShell에서 `.\AcerLight.exe probe | Out-Host` (100% 읽기 전용)를 실행하거나 트레이 메뉴의 **Copy Diagnostics** 결과를 Issue로 공유해 주시면 호환 모델 표를 확장할 수 있습니다.

---

## Swift SFG16-71 / BIOS V1.14 팬 매핑 (소스 빌드)

이 기기에서는 **모드 번호만 바꾸면 Normal이 Performance보다 더 빠르게 돌 수 있습니다**. AC 전원에서 알려진 모드를 읽은 뒤 트레이, `mode set`, `boot-apply`로 모드를 적용하면 정품 Quick Access가 초기화할 때 쓰는 **Launch Manager** 플래그도 켭니다. 같은 모드를 다시 선택해도 적용됩니다. 다른 기기·BIOS, 배터리 전원, AC 여부 미확인 시에는 이 플래그를 켜지 않습니다. `--force`도 이 조건을 우회하지 않습니다.

정품 서비스가 꺼진 상태에서 약 23.5 W 부하로 측정한 두 팬의 평균 회전수는 Silent **3,750 / 3,813**, Normal **5,711 / 5,626**, Performance **6,727 / 7,042 RPM**이었습니다. 이는 특정 부하에서의 관측값이며 고정 목표 RPM이 아닙니다.

- **전력 주의**: 팬 전용 플래그가 아닙니다. 실기에서 고부하 시 기존 35 W를 넘어 부스트했습니다. Silent에서도 순간 전력과 온도가 올라갈 수 있습니다.
- `mode get`은 모드만 표시합니다. `probe`나 `self-test`는 플래그를 바꾸지 않으며, RPM이나 플래그 상태를 읽지 않습니다. 자가 테스트는 복구할 수 있는 알려진 모드에서만 시작합니다.
- **해제**: `AcerQAAgentSvis`가 실행 중이 아닐 때 관리자 PowerShell로 `.\AcerLight.exe fan release | Out-Host`를 실행하면 모드는 유지하고 플래그를 끕니다. 앱 종료나 AC 분리 시 자동 해제하지 않습니다. 다음 AC 모드 적용(예약 작업 포함) 시 다시 켜집니다.
- 절전 복귀, 단축키, 배터리 동작은 미검증입니다. 정품 서비스 종료 등으로 플래그가 초기화되면 AC에서 모드를 다시 적용하세요. [실측 보고서](docs/THERMAL_MODE_VERIFICATION.ko.md) · [읽기 전용 Intel 전력 정책 확인](tools/Read-SwiftPolicy.ps1)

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

# Auto 모드(Normal <-> Performance) 제어 및 실시간 텔레메트리 확인
.\AcerLight.exe auto on | Out-Host
.\AcerLight.exe auto off | Out-Host
.\AcerLight.exe auto status | Out-Host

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

설정(`settings.ini`)과 활동 로그는 실행 파일 옆이 아닌 `%LOCALAPPDATA%\AcerLight\` (`SYSTEM` 부팅 작업은 `%ProgramData%\AcerLight\boot.log`)에만 기록됩니다.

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
