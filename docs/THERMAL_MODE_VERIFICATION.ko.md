# AcerLight 열/동작 모드 매핑 실증 조사 보고서 — SFG16-71 V1.14

> **작성일**: 2026-12-19 · **EC 직접 측정 추가**: 2026-12-20<br>
> **측정 기준 빌드**: `AcerLight` (`main` @ `7e24d71`, v1.1.0 — 실험 시작 시점)<br>
> **검증 기기**: `Acer Swift Go 16 OLED` (`SFG16-71`) · `13th Gen Intel Core i5-13420H` (4P+4E, 8C/12T) · BIOS `V1.14` (2026-05-27) · Windows 11 Pro 25H2 (Build 26200)<br>
> **기준 환경**: AC 전원 연결(배터리 79%, 충전 제한 80% 활성), Windows 전원 오버레이 `Best Performance` (`ded574b5-...`), Acer OEM 서비스(`AcerQAAgentSvis` 등) 중지 상태, Intel IPF/DPTF (`ipfsvc`, `dptftcs`, `WUDFHost` + `ipf_umdf2.dll`) 정상 실행 상태

---

## 최종 결론 (12월 20일)

**모드 코드는 맞았지만 정품 서비스가 별도로 보내는 초기화 명령이 빠져 있었다.** 모드만 바꾸면 Normal이 Performance보다 더 빠르게 도는 현상이 실측됐다. Quick Access의 `SetLaunchManager(1)`을 재현하자 정품 서비스 없이도 약 23.5 W에서 두 팬 모두 **Silent < Normal < Performance**가 되었다. `0/2/3`을 맞바꾸지 않는다.

- 6절: 공식 앱과 서비스 두 버전의 제어 경로, LM만 바꾼 시험, [1,335개 표본](SFG16-71-V1.14-AC.csv).
- 7절: 수정 빌드 측정, 해제 방법, 전력 영향. **LM을 켜면 35 W를 넘는 부스트도 가능하므로 팬만 바뀌는 것이 아니다.** 검증 범위는 이 모델·BIOS의 AC 전원이다.
- 1~5절은 초기 증상과 간접 측정 기록이다. 당시 LM은 측정하지 않았다.

## 1. 조사 목적 및 사용자 가설

`AcerLight`의 3가지 열/동작 모드(`Normal`, `Silent`, `Performance`)가 실제 하드웨어에서 아래와 같이 **밀려서/잘못 매핑**되어 동작하는지 실기 부하 테스트와 펌웨어/바이너리 분석으로 검증한다.

- **사용자 가설**:
  - `Normal` → 실제로는 **Performance**처럼 동작
  - `Silent` → 실제로는 **Normal**처럼 동작
  - `Performance` → 실제로는 **Silent**처럼 동작

---

## 2. 12월 19일 간접 측정 요약 (직접 측정은 6절)

### 결론 A: `AcerLight`의 WMI 코드 매핑 자체는 공식 소프트웨어·BIOS ACPI·Intel DPTF와 일치함
- 공식 `AcerQAAgent.exe` 역어셈블리, 실기 BIOS ACPI `SSDF`(`WMAA`) AML, Intel DPTF `GDDV`(`APAT`/`APCT`/`PSVT`/`EPOT`), 그리고 실기 부하/이벤트 측정 **모두 현재 `AcerLight` 매핑(`Normal=0x0000_0007`, `Silent=0x0002_0007`, `Performance=0x0003_0007`)과 정확히 일치**한다.
- 특히 실기 부하에서 **`Silent (0x0002_0007)`만 고온(`SEN3 ≥ 55°C`) 시 CPU 전력을 `35.0 W → 24.3~28.0 W`로 즉시 스로틀링**하고, **`Performance (0x0003_0007)` 진입/이탈 시에만 Intel IPF(`WUDFHost.exe`)가 `ih4st_performance` EPOT 전환 이벤트(Event ID 12)를 발생**시킨다.
- 따라서 **DPTF 전력 정책 기준으로는 `AcerLight`의 매핑 버그가 아니며**, 임의로 상수를 맞바꾸면 BIOS/DPTF/공식 앱 규격과 어긋나게 된다.

### 결론 B: 정품 서비스 중지 상태에서 Normal이 Performance보다 더 강하게 냉각했다

- 35 W 부하에서 `Performance ↔ Normal`을 반복 전환한 두 실험(`step_response`, `reversal_test`)에서 Normal로 바꾸면 초기에 온도가 더 오르기도 했지만 이후 내려갔다. `reversal_test` 각 구간 종료 시 `TCPU - SEN3`는 Normal **23~25°C**, Performance **28~29°C**였다.
- 50초 단독 부하(`bench_modes`)의 최고 CPU 온도 / 부하 해제 13초 뒤 온도는 Normal **80 / 53°C**, Silent **82 / 56°C**, Performance **84 / 57°C**였다.
- 이는 냉각 차이의 **간접 증거**다. 당시는 팬 RPM이나 Launch Manager 상태를 측정하지 않았으므로 이 결과만으로 원인을 특정하지 않는다. 6절에서 모드와 TCC offset을 고정한 채 LM만 바꿔 검증했다.

---

## 3. 정적 분석 및 라이브 BIOS 펌웨어 검증 결과

### 3.1 `AcerLight` · `AcerQAAgent.exe` · 라이브 BIOS ACPI(`SSDF`/`SSDT`) 비교표

| `AcerLight` 모드 | `SetFunction` 입력 | `GetFunction(7)` Readback | `AcerQAAgent.exe` WSS / `SwitchFanTableStatus` | BIOS `WMAA` `\ODV0` 설정 | Intel DPTF `APAT` 프로파일 | `PL1 MIN / MAX` (`PL2`, `Tau`) | `TccOffset` (TCC 동작 기준) | `PSVT` 스로틀 기준 (`SEN2 / SEN3`) | `EPOT` 테이블 |
|---|---:|---:|---|---|---|---:|---:|---|---|
| **Silent** | `0x0002_0007` | `0x0006_0200` | WSS `0` / `2` | `\ODV1 - 1` (`36`) | `IH6ST_Silent_H45` | `20 W / 35 W` (`64 W`, `28 s`) | `8` (`92°C`) | `IH6ST_U15` (**`40°C / 55°C`**) | `ih4st` |
| **Normal** | `0x0000_0007` | `0x0006_0000` | WSS `1` / `0` | `\ODV1` (`37`) | `IH6ST_Normal_H45` | `35 W / 45 W` (`64 W`, `28 s`) | `8` (`92°C`) | `IH6ST_H45` (`42°C / 65°C`) | `ih4st` |
| **Performance** | `0x0003_0007` | `0x0006_0300` | WSS `2` / `3` | `\ODV1 + 1` (`38`) | `IH6ST_Performance_H45` | `45 W / 45 W` (`82 W`, `56 s`) | `0` (`100°C`) | `IH6ST_H45` (`42°C / 65°C`) | **`ih4st_performance`** |

이 CPU의 기준 온도(TjMax)는 100°C다. TCC offset이 8°C이면 열 제어 동작 기준은 92°C다. 모드가 TjMax 자체를 바꾸는 것은 아니다.

### 3.2 세부 확인 사항
1. **`AcerQAAgent.exe` 역어셈블리** (`SetFanStatus` @ `0x140326540`, `GetSwitchFanTableCurrentStatus` @ `0x1403267d0`, `GetSwitchFanTableCapability` @ `0x140326280`, `HandleSystemUsageControlSet` @ `0x1403859b0`):
   - 비-Vero 기종(`SFG16-71`)은 모드 변경 시 `APGeAction.SetFunction` 호출 및 `C:\ProgramData\Acer\QA\settings.json` 기록을 수행한다. **서비스 초기화 때 수행하는 별도 LM 등록**은 6절 참조.
   - 펌웨어 capability mask는 `0x06` (bit 1 = Silent, bit 2 = Performance + 기본 Normal).
2. **라이브 BIOS `SSDF` `WMAA` (`0x6fbb..0x70ec`) 동작 순서**:
   - **1단계 (EC/SMM 경로)**: `WSMI(Arg1, Arg2)` 호출 → SMI 포트 `0xD0` 트리거. *(이 SMM/EC 내부 팬 테이블 로직은 ACPI 바깥 영역이라 정적 확인 불가)*
   - **2단계 (Intel DPTF 경로)**: `Arg1 == 1 && Arg2[0] == 7`이면 `Arg2[2]`에 따라 `\ODV0`를 `37(Normal)` / `36(Silent)` / `38(Perf)`로 갱신하고 `\_SB.IETM.ODVP()` 및 `Notify(\_SB.IETM, 0x88)`를 실행.
3. **비표준 모드 선택자 확인**:
   - `0x0001_0007`: BIOS가 수락(`rc=0`, readback `0x0006_0100`)하지만 capability mask에 없고 `WMAA`의 `\ODV0` 분기에서도 처리되지 않는다.
   - `0x0004_0007` (Turbo): BIOS가 거부(`rc=0xE1`).
4. **WMI 경로의 팬 RPM 센서 부재**:
   - 라이브 `SSDF` `Method GGSI` (`0x5b0..0x726`)에서 `group 2`가 상수 `0`을 반환함이 확인되었고, `Win32_Fan`은 비어 있으며 `AcerGamingFunction` 게터(`FanSpeed=0x2`, `FanBehavior=0x2`, `Profile=0x1`)는 모드 변경과 무관하게 고정값을 반환한다.
   - 따라서 **당시 시험한 WMI 경로로는** RPM을 직접 읽지 못했으며, **동일 RAPL 전력(`PKG`) 조건에서의 `TCPU` 추이, `Δ(TCPU - SEN3)`, 쿨다운 속도**를 팬 냉각 성능의 물리적 지표로 사용했다.

---

## 4. 실기 부하 실증 데이터 (`SFG16-71`)

모든 CPU 부하는 스레드 어피니티 고정(0..11) + EcoQoS 비활성화 + `ABOVE_NORMAL` 우선순위를 적용한 AVX2/FMA 부하 도구(`cpu_burn.exe`)로 수행했다.

### 4.1 실험 1 — Intel IPF `EPOT` 전환 이벤트 검증 (`test_epot`)
모드 전환 직후 `Microsoft-Windows-UserModePowerService` Event ID 12 (`WUDFHost.exe` PID 1744 / `ipf_umdf2.dll`) 발생 횟수:

| 전환 (`이전 → 이후`) | `SetFunction` 입력 | Readback | Event ID 12 횟수 | 의미 |
|---|---:|---:|---:|---|
| `0x00060300 (Perf)` → `Normal` | `0x0000_0007` | `0x0006_0000` | **2** | `ih4st_performance → ih4st` 이탈 |
| `Normal` → `Silent` | `0x0002_0007` | `0x0006_0200` | 0 | 둘 다 `ih4st` |
| `Silent` → `Normal` | `0x0000_0007` | `0x0006_0000` | 0 | 둘 다 `ih4st` |
| `Normal` → `Performance` | `0x0003_0007` | `0x0006_0300` | **2** | `ih4st → ih4st_performance` 진입 |
| `Performance` → `Normal` | `0x0000_0007` | `0x0006_0000` | **2** | `ih4st_performance → ih4st` 이탈 |
| `Normal` → `0x01` → `Silent` | `0x0001_0007` / `0x0002_0007` | `0x0006_0100` / `0x0006_0200` | 0 | `ih4st` 유지 |
| `Silent` → `Performance` | `0x0003_0007` | `0x0006_0300` | **2** | `ih4st → ih4st_performance` 진입 |
| `Performance` → `Silent` | `0x0002_0007` | `0x0006_0200` | **2** | `ih4st_performance → ih4st` 이탈 |

→ **`0x0003_0007`만 Intel DPTF의 `IH6ST_Performance_H45` (`ih4st_performance`)를 활성화함을 실증.**

---

### 4.2 실험 2 — 모드별 50초 단독 부하 + 쿨다운 (`bench_modes`, 12스레드)
실행 순서: `Silent` → `Normal` → `Performance` (각 구간 전 `TCPU ≤ 52°C`, `SEN3 ≤ 45°C` 대기).

| 모드 (실행 순) | Readback | 시작 `TCPU / SEN3` | `PKG(W)` (`0~32s`) | `Peak TCPU` | `Avg TCPU` | 종료 시 `SEN3` | 쿨다운 `+13s TCPU` | 50초 처리량 (`blocks/s`) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **Silent** (1번) | `0x0006_0200` | `46°C / 41°C` | `35.0 W` | `82°C` | `75.8°C` | `53°C` | `56°C` | `721,272` |
| **Normal** (2번) | `0x0006_0000` | `47°C / 45°C` | `35.0 W` | **`80°C`** | **`75.6°C`** | `53°C` | **`53°C`** | `723,924` |
| **Performance** (3번) | `0x0006_0300` | `46°C / 45°C` | `35.0 W` | **`84°C`** | **`77.8°C`** | `54°C` | **`57°C`** | **`735,350`** |

- **`Normal`은 `Silent`보다 더 따뜻한 섀시(`SEN3 45°C vs 41°C`)에서 시작했는데도 최고 온도가 2°C 더 낮았고(`80°C vs 82°C`), 쿨다운 속도도 가장 빨랐다(`+13초 53°C`).**
- **`Performance`는 연산 처리량은 소폭 최고(`735.4k`)였으나, 최고 온도(`84°C`)와 쿨다운 온도(`57°C`)가 가장 높았다.**

---

### 4.3 실험 3 — 240초 연속 부하 중 실시간 모드 전환 (`step_response`, 12스레드, 40초 간격)

| 구간 (`t`) | 모드 | `PKG(W)` 추이 | `EffMHz` 추이 | `TCPU` 추이 | `SEN3` 추이 | 핵심 관찰 |
|---|---|---:|---:|---:|---:|---|
| `0~40s` | `Silent (0x02)` | `35.0 W` | `3340~3389` | `66 → 80°C` | `42 → 51°C` | `SEN3 < 55°C`라 스로틀 미발동 |
| `40~80s` | `Normal (0x00)` | `35.0 W` | `3336~3380` | `81 → 84 → 82°C` | `51 → 56°C` | `SEN3` 상승에도 `TCPU` 하강 |
| `80~120s` | `Perf (0x03)` | `35.0 W` | `3333~3369` | **`81 → 86°C`** | `56 → 58°C` | 전환 직후 `TCPU` +5°C 상승 |
| `120~160s` | `Normal (0x00)` | `35.0 W` | `3334~3356` | **`87 → 88 → 85°C`** | `59 → 60°C` | 전환 후 `TCPU` 다시 -3°C 하강 |
| `160~200s` | `Silent (0x02)` | **`35.0 → 28.0 W`** | **`3351 → 3087`** | `85 → 78°C` | `60 → 59°C` | **`SEN3 ≥ 55°C` 초과 → DPTF `IH6ST_U15` 즉시 스로틀** |
| `200~242s` | `Perf (0x03)` | **`28.0 → 35.0 W`** | **`3086 → 3355`** | **`81 → 89°C`** | `59 → 61°C` | 스로틀 즉시 해제 + `TCPU` 급상승 |

---

### 4.4 실험 4 — `Perf ↔ Normal` 5단계 역전 검증 (`reversal_test`, 약 270초 연속 부하)
순서와 열적 관성의 영향을 비교하기 위해 `Perf`부터 시작하여 `Perf → Normal → Perf → Normal → Silent` 순으로 전환했다(첫 네 구간은 각 55초, 마지막은 약 49초).

| Phase (`t`) | 모드 | 구간 후반 25초 평균 `PKG(W)` | 구간 내 `TCPU` 추이 | 종료 시 `TCPU / SEN3` | **`Δ(TCPU - SEN3)`** | 후반 25초 평균 `EffMHz` |
|---|---|---:|---|---:|---:|---:|
| Phase 0 (`0~55s`) | `0x0003_0007 (Perf)` | `35.0 W` | `67 → 84°C` (상승) | `83°C / 54°C` | **`29°C`** | `3315` |
| Phase 1 (`55~110s`) | `0x0000_0007 (Normal)` | `35.0 W` | `84 → 85 → 83°C` (**하강**) | `83°C / 58°C` | **`25°C`** (-4°C) | `3356` |
| Phase 2 (`110~165s`) | `0x0003_0007 (Perf)` | `35.0 W` | `82 → 89°C` (**+7°C 상승**) | `89°C / 61°C` | **`28°C`** (+3°C) | `3340` |
| Phase 3 (`165~220s`) | `0x0000_0007 (Normal)` | `35.0 W` | `89 → 85°C` (**-4°C 하강**) | `85°C / 62°C` | **`23°C`** (-5°C) | `3359` |
| Phase 4 (`220~269s`) | `0x0002_0007 (Silent)` | **`26.9 W`** (종료 `24.3 W`) | `84 → 73°C` (전력 스로틀) | `73°C / 59°C` | `14°C` (저전력) | **`3037`** (종료 `2863`) |

- **결정적 입증**:
  1. **전력 정책**: `0x0002_0007 (Silent)`만이 `SEN3 ≥ 55°C`에서 전력을 `35.0 W → 24.3 W`까지 단계적으로 제한한다(`IH6ST_Silent_H45`).
  2. **냉각의 간접 지표**: 동일 `35.0 W` 발열에서 **Normal 구간의 CPU와 SEN3 온도 차가 직전 Performance 구간보다 각각 4°C, 5°C 작았다.** (`Δ(TCPU - SEN3)` 기준 `23~25°C` vs `28~29°C`).

---

### 4.5 실험 5 — 단기 버스트(`burst_test`) 및 스레드별 전력 보정(`cal_threads`)
- **8초 단기 버스트**: `0x0000_0007`, `0x0001_0007`, `0x0002_0007`, `0x0003_0007` 모두 1초 차부터 `35.0 W` 고정 (`PL2=64W/82W` 부스트 미발생), `AcerGamingFunction` 게터 변화 없음.
- **스레드별 전력 프로파일** (`cal_threads`, 5초 측정):
  - `1T: 13.5 W` · `2T: 14.9 W` · `3T: 21.8 W` · `4T: 23.1 W` · `6T: 29.6 W` · `8T: 35.0 W` · `12T: 35.0 W`

---

## 5. 12월 19일 가설 (6~7절에서 추가 검증)

다음은 LM 플래그를 분리하기 전의 가설이다. 6절에서 TCC와 모드를 고정한 채 회전수가 달라지는 것을 확인했으므로 이 두 가설만으로는 설명할 수 없다.

`APGeAction.SetFunction`은 BIOS `WMAA`에서 **두 경로**를 순차 호출한다.

```text
APGeAction.SetFunction(uiInput)
  ├── 1) WSMI(1, uiInput)  ──► SMM (SMI 0xD0) ──► EC 팬 테이블 / EC 전력 제어  [비공개 펌웨어 영역]
  └── 2) \ODV0 갱신 + Notify(\_SB.IETM, 0x88) ──► Intel IPF / DPTF 정책         [ACPI/GDDV 및 실기 대조]
```

- **2번 경로(Intel DPTF)**는 `Silent(36) < Normal(37) < Performance(38)`로 **전력 한도 기준 정방향**임이 코드와 실기 모두에서 증명되었다.
- **1번 경로(SMM → EC 팬 곡선)**에서 `Normal (0x0000_0007)`의 실제 냉각력이 `Performance (0x0003_0007)`보다 더 강하게 동작한다. 가능한 원인은 두 가지다.
  1. **BIOS `V1.14` / EC 팬 테이블 자체의 특성 또는 버그**: EC 측에서 `0x0000_0007`과 `0x0003_0007`의 팬 곡선이 기대와 다르게 설정(또는 역전)되어 있을 가능성.
  2. **목표 온도(`TccOffset`) 연동 차이**: `Normal`은 `TCC 동작 기준 92°C`, `Performance`는 `TCC 동작 기준 100°C`로 설계되어 있어 EC가 `Normal`에서 더 낮은 온도 구간부터 팬을 세게 돌리거나, `35.0 W` 상한이 걸린 상태에서 `Performance`가 본래 의도된 `45W/82W` 영역에 진입하지 못해 팬 단계가 올라가지 않았을 가능성.

---

## 6. 12월 20일: 실제 팬 회전수와 전력 정책 동시 측정

### 측정 경로와 검증

- 같은 노트북, BIOS V1.14, AC, Best Performance. 기존 트레이와 Intel IPF는 그대로 두었다. 전환은 공식 코드 `0/2/3`으로만 했으며, `0x01`은 지원 마스크에 없고 DPTF 상태가 남을 수 있어 제외했다. 부하 종료·오류 시 `finally`에서 시작 모드(`0x00060300`)를 쓰고 다시 읽었다.
- 라이브 DSDT의 `EC0.PECM`은 **SystemMemory** 영역이다. `Field`의 비트 길이와 예약 영역을 누적하면 `C1FR`과 `G1FR`은 각각 오프셋 `0x13`, `0x15`의 16비트 필드다. 이 기기에서 **ACPI EC 읽기**로 같은 오프셋의 리틀 엔디언 두 쌍을 측정했다. 두 주소 공간이 항상 같다는 가정은 하지 않는다. `0xB0`/`0xB6`/`0xB7`의 `CTMP`/`EST1`/`EST2`도 기존 TCPU/SEN2/SEN3와 대응하는지 확인했다.
- ACPI 이름은 [NBFC-Linux의 읽기 후보 목록](https://github.com/nbfc-linux/nbfc-linux/blob/ba40a71/tools/config_rating_rules.py)과 일치한다. 부하와 모드에 따라 두 값이 서로 다른 속도로 수 초에 걸쳐 오르내리고, `5000 = 300000 / 60`, `4918 = floor(300000 / 61)`처럼 회전 주기 카운터의 역수로 양자화돼 있다. 이 보고서의 RPM은 **EC 보고값**이다. 외부 회전계로 절대 오차를 교정하거나 각 채널의 물리적 좌우 위치를 확인하지는 않았다.
- 실험 전용: 서명 검증한 [PawnIO 2.2.0](https://github.com/namazso/PawnIO.Setup/releases/tag/2.2.0) 표준판과 [공식 모듈 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12) `LpcACPIEC`, `IntelMSR`, `IntelMCHBAR`. EC는 `Access_EC` 뮤텍스와 타임아웃을 적용한 `RD_EC`만 사용. **EC 데이터·MSR·MMIO 쓰기, PWM 고정, 펌웨어 변경 없음**. 이 경로는 앱에 포함하지 않는다. 예비 측정에서 EC busy로 즉시 중단·복구한 뒤 실제 비교에서는 센서 7바이트만 읽고 busy 시 350 ms 후 한 번 재시도했다. 수정 빌드 재측정에서는 310/455 ms 후 최대 두 번으로 제한했다.
- CPU 패키지 전력은 `MSR 0x611`의 32비트 에너지 증가량 × `2^-14 J` / 실제 경과 시간(`0x606` 단위 확인). CPU 패키지 온도는 `0x1B1`의 DTS, TCC offset은 `0x1A2`, 한도는 `0x610`과 `MCHBAR+0x59A0`에서 읽었다. 각 구간에서 `APGeAction`을 재확인했으며, 일부 실험에서는 Intel IPF의 [GET 명령](https://github.com/intel/dptf/blob/4686995/Common/esif_sdk_primitive_type.h)도 대조했다. AC 이탈, CPU 또는 EC CPU 92°C 이상, SEN3 65°C 이상, 센서 이상이면 중단하도록 했다.
- [시계열 CSV](SFG16-71-V1.14-AC.csv): `phase`는 구간 번호(99는 부하 해제 후), `sec`는 구간 내 표본 번호, `t`는 실측 경과 초, `id`는 WMI 선택값, `rb`는 확인한 모드(hex), `f1/f2`는 위 두 채널, `limit`은 `MSR 0x64F` 하위 16비트(hex). 약 1초 간격이며 WMI 조회 시 편차가 있다. 비교표는 각 부하 구간 **마지막 15표본**의 평균(전력은 `Δt` 가중), 한도는 해당 창의 최솟값이다. 전체 구간의 평균이나 목표 고정 RPM이 아니다. `powerABA`의 짧은 전력 비교는 7절의 별도 집계 기준을 사용했다.
- `lm`은 구간별로 확인한 LM 상태(별도 기록이 없으면 빈칸), `rb`와 `ipf*`는 최근 확인한 값이다. 매 표본마다 WMI를 호출하지 않았다. `dt`는 전력 계산 구간(초, ms 반올림), `pkg`는 CPU 패키지 전력(W), `temp`는 패키지 DTS, `ecT/s2/s3`는 EC 온도(°C), `msrPL*`/`mmPL*`/`ipfPL*`는 각각 MSR/MMIO/IPF 한도(W), `tcc/ipfTcc`는 TCC offset(°C)이다. 공란은 0이 아니다.

### 정품 AcerSense와 서비스의 제어 코드 대조

앱은 초기 설치 안내까지만 실행했다. 앱의 실제 버튼 조작이나 UAC 승인을 가정하지 않는다. 아래는 **공식 배포본 정적 분석**, **설치된 정품 서비스 기동/중지**, **WMI 단독 실험**을 나눠 검증한 결과다. 바이너리와 앱 소스는 저장소에 포함하지 않는다.

- AcerSense 5.0.2048.0 x64의 `app.asar` → `dist/widgets/main/main.08e57620224f58e4.js` (JS SHA-256 `1c5e99f2193a98fca49a60ab8e30db3d1d8ff26a4b050f1bb314ba1fcd68b194`). UI `ChangeUsageMode`가 모드 이름을 `ci` 열거형으로 변환한다. `setQAValue`의 `SystemUsageControl` 분기는 `Silent`일 때만 앱의 Whisper 상태를 켜고, 실제 어댑터는 숫자 그대로 Quick Access에 전달한다. `sendRequestPacket`은 `0`도 값으로 인정한다. 값이 없으면 Get, 있으면 Set의 `Param1`이다. 앱 내 시뮬레이터의 배열이나 Vero 전용 분기를 이 기기의 펌웨어 값으로 사용하면 안 된다.
- 일반 모드 경로: `Silent / Normal / Performance` → UI `0 / 1 / 2` → QA `2 / 0 / 3` → `SetFanStatus` → `BIOSSetFunction((id << 16) | 7)`. `settings.json`의 `FanStatus`는 캐시라서 외부 WMI로 변경한 뒤에는 실제 리드백과 다를 수 있다.
- **별도 초기화 경로**: 일반 WMI 객체의 vtable에서 `+0x18`은 `SetFanStatus`, `+0xA0`은 `SetLaunchManager`. 초기화 시 후자를 `1`, 해제 시 `0`으로 호출한다. 두 정품 x64 실행 파일 모두 아래 결과가 같다. 오프셋은 이미지 베이스 제외 RVA, 버전별로 구별한다.

| 코드 위치 | 5.0.2048 동봉 QA 1.4.38 (정적) | 기기 설치 QA 1.4.50 (정적 + 실기) |
|---|---:|---:|
| 일반 `SystemUsageControl` Set 변환부 진입 / `+0x18` 호출 | `382CA0 / 382F59` | `3859B0 / 385C69` |
| `SetFanStatus` / `SetLaunchManager` | `3247D0 / 31F950` | `326540 / 3216C0` |
| LM 인자 구성 시작 / BIOS 호출 | `31FB56 / 31FB71` | `3218C6 / 3218E1` |
| `+0xA0` 등록 / 해제 호출 예 | `3ADD0D / 3B0FF7` | `3B0C5D / 3B3F47` |

두 파일 모두 Authenticode `Valid`. SHA-256: 1.4.38 `96A52F5D13CB22679D12B23529F0B49A3020E0A00FA54A902000C4EAE8C8B4EA`, 1.4.50 `23A03937B1E111B1DD2C98603E4D060C613CC5E8CD97C3DBD2936C5586321D74`.

```text
APGeAction.SetFunction(uiInput: uint64)
  profile  = (id << 16) | 7
  LM       = (active << 40) | 0x0001_00FF_FFFF_FF01
  LM on    = 0x0001_01FF_FFFF_FF01   LE: 01 FF FF FF FF 01 01 00
  LM off   = 0x0001_00FF_FFFF_FF01   LE: 01 FF FF FF FF 00 01 00
```

`LM`의 첫 바이트는 기능 번호 `1`이다. 팬 **선택자 1**(`0x0001_0007`)과 다르다. [Linux acer-wmi 구조체](https://github.com/torvalds/linux/blob/master/drivers/platform/x86/acer-wmi.c#L236-L257)와 [LM 활성화 코드](https://github.com/torvalds/linux/blob/master/drivers/platform/x86/acer-wmi.c#L2630-L2674)도 같은 GUID `61EF69EA-865C-4BC3-A502-A0DEBA0CB531`, 메서드 1, 기본 장치 필드 `FFFF/FFFF`, `app_status`와 `app_mask=01`을 사용한다. 마스크는 Launch Manager 한 비트만 지정한다. `GetFunction(1)`은 이 기기에서 `E2`여서 조회 수단으로 쓰지 않았다. 실제 상태 변화는 DSDT `PECM` 필드 `LMEN`에 대응하는 EC `0x03` bit 0 (`40` ↔ `41`, hex)을 별도로 읽어 확인했다.

### 서비스 분리와 인과 확인

- `cross` (4T): 정품 서비스 없이 `2→0→3→2→3→0→2`로 전환했다. 첫 구간은 예열 15초 포함 54초, 이후 구간은 각 39초였다. SEN3 최고 48°C. Normal은 6,373/6,443 및 6,676/6,435 RPM, Performance는 4,736/4,787 및 4,918/4,891 RPM. Silent 첫 구간 4,967/4,940 RPM. **Silent와 Performance가 겹치므로 세 모드의 단순 순환 치환이 아니다.**
- `agents` (4T): 기존 AcerLight로 모드를 바꾸되 정품 QA, DI, CC, ASMSvc를 함께 켜면 Performance 6,382/6,777, Normal 4,972/5,591, Silent 3,676/3,926 RPM. WMI 응답 지연으로 표본 간격이 흔들려 방향 비교로만 사용했다. `noasm`에서 ASMSvc만 끈 뒤에도 순서 유지. `after`에서 모두 끄자 다시 Normal 6,618/6,120 > Performance 4,843/4,907.
- `qa` (4T): QA만 기동하니 약 1분 뒤 `LMEN=1`이었다(약 47초 시점 0, 약 64초 시점 1). 구간 0은 초기화 전이라 대조에서 제외한다. 구간 1 Silent 3,750/3,700, 구간 2 Normal 5,726/5,113. 서비스 중지 후 `LMEN=0`으로 복귀했다. 따라서 단순히 서비스 상태가 Running인지로는 플래그 상태를 알 수 없다.
- `flag` (4T, 모든 에이전트 중지): **구간 0 → 1은 프로필 쓰기조차 반복하지 않고 LM만 켰다**. 구간 4 → 5는 같은 Performance를 재요청한 직후 LM을 껐다. 아래 네 구간 모두 리드백 `00060300`, MMIO PL1/PL2 `45/82 W`, TCC offset `0`이었다.

| phase | LM | 패키지 W | C1FR / G1FR RPM | CTMP / SEN3 °C |
|---:|---:|---:|---:|---:|
| 0 | 0 | 23.22 | 4,918 / 4,913 | 69.5 / 46.8 |
| 1 | 1 | 23.24 | 6,818 / 6,929 | 68.7 / 47.1 |
| 4 | 1 | 22.84 | 6,250 / 6,666 | 67.4 / 47.0 |
| 5 | 0 | 22.91 | 4,940 / 4,844 | 69.5 / 47.0 |

따라서 **LM 활성화가 이 조건에서 팬 반응을 바꾸기에 충분**하다. 임의로 전력 프로필을 치환할 필요가 없다. 단, 두 팬의 응답 시간은 다르다. `flag` 구간 2처럼 Performance 직후 Silent로 내리면 두 번째 팬이 30초가 지나도 아직 감속 중일 수 있다. 측정 RPM은 고정 설정값이나 모든 온도에서의 절대 순위가 아니다.

## 7. 수정 빌드 실기 검증과 35 W 문제

### 수정 빌드, 에이전트 없음 (`candidate`, 4T)

설치본을 교체하지 않고 Windows 11 개발 PC에서 빌드한 x64 release EXE를 노트북에 복사해 해시를 대조했다. 서비스 4개가 모두 중지·사용 안 함인 상태에서 **실제 `AcerLight.exe mode set`**을 차례로 실행했다. Silent 50초 → Normal 40초 → Performance 40초. 앞선 시도는 EC 읽기 재시도 실패로 중단·복구했으며 아래는 두 번째의 완주 데이터다. CPU 패키지 최고 74°C, SEN3 최고 49°C. 세 구간 모두 `LMEN=1`.

| 모드 | WMI 리드백 | 패키지 W | C1FR / G1FR RPM | CTMP / SEN3 °C | MMIO PL1 / PL2 W | TCC offset °C |
|---|---:|---:|---:|---:|---:|---:|
| Silent | `00060200` | 23.52 | 3,750 / 3,813 | 71.3 / 46.1 | 35 / 64 | 8 |
| Normal | `00060000` | 23.48 | 5,711 / 5,626 | 71.1 / 48.8 | 45 / 64 | 8 |
| Performance | `00060300` | 23.55 | 6,727 / 7,042 | 67.8 / 47.1 | 45 / 82 | 0 |

두 채널 모두 **Silent < Normal < Performance**다. 전력 제어용 모드 번호를 바꾸거나 팬 PWM을 직접 쓰지 않고 정품 서비스가 켜져 있을 때의 순서를 재현했다. 실측한 것은 전환 후 특정 온도 범위의 회전수다. EC 내부 전체 온도별 팬 곡선, 개별 팬의 물리 위치, 제조사의 목표 RPM, 절전 복귀·단축키·배터리 전원 동작까지 알아낸 것은 아니다.

### 부하를 키우면 팬뿐 아니라 전력도 바뀐다

1. `heavy`: 기존 빌드, 정품 서비스 중지, 10T `2→0→3→0→3→2` 각 36초. 첫 5개 구간 후반 전력은 모두 35.00 W였다. Normal 두 구간 6,676/6,328 및 7,059/6,214 RPM, Performance 4,771/4,870 및 4,761/4,902 RPM. 마지막 Silent에서는 SEN3 약 57°C에서 MMIO PL1이 32 W에서 29 W까지 내려갔고 평균 29.62 W, `limit=0400`이었다. 쿨다운에서 PL1 최저 28 W. 하드웨어 MSR `0x610`의 45/82 W만 읽으면 이 변화를 놓친다.
2. `candidate10`: 수정 빌드, 10T Silent. MMIO 35/64 W, TCC offset 8°C인데도 **부하 초반 2~15번째 표본에서 약 44~50 W**가 관측됐다. PL1은 순간 전력 상한이 아니다. 다음 표본에서 CPU 패키지가 **92°C**(EC 91°C, SEN3 48°C)에 도달해 중단 조건이 동작했다. 해당 표본은 CSV 기록 전 검사에서 걸렸다. 부하를 즉시 종료하고 Performance 및 `LMEN=0` 복구를 확인했다. **고부하 안정성·지속 전력 시험으로 해석하지 않는다.**
3. `powerABA`: 충분히 식힌 뒤 더 낮은 8T, CPU 88°C 중단 조건으로 **Performance 고정, LM만 0 → 1 → 0**으로 바꿨다. 모드 쓰기는 최초 한 번. 구간당 8초, 시작·전환 경계를 포함한 첫 표본을 각 구간에서 동일하게 빼고 나머지 7개를 `sum(pkg × dt) / sum(dt)`로 계산했다. 패키지 최고 81°C.

| phase | LM | 패키지 W | MSR / MMIO PL1·PL2 W | `0x64F` 하위 16비트 | 모드 |
|---:|---:|---:|---|---|---|
| 0 | 0 | 34.98 | 45·82 / 45·82 | `0800` | `00060300` |
| 1 | 1 | 39.16 | 45·82 / 45·82 | `1000` | `00060300` |
| 2 | 0 | 35.00 | 45·82 / 45·82 | `0800` | `00060300` |

**같은 전원·같은 부하·같은 모드에서 35 W 제한 양상이 LM에 따라 가역적으로 바뀐다.** 적어도 이 기기의 이 조건에서는 단순히 어댑터 출력 부족이나 모드 오매핑만으로는 설명할 수 없다. `0x64F`의 패키지 전력 제한 사유 비트 11이 LM을 켜면 사라졌고 끄면 돌아왔다. 다만 이 실험만으로 35 W의 실제 프로그래밍 경로가 EC/PECI인지 다른 플랫폼 제어인지, 또는 장시간 전력 한도가 얼마인지는 확정할 수 없다. AcerLight는 전력 한도 레지스터를 쓰지 않는다. **LM은 팬 전용 플래그가 아니며 Silent라도 순간 부스트와 온도가 증가할 수 있다.**

### 적용 범위와 복구

- `src/hardware.rs`: 제조사 `Acer`, 모델 `Swift SFG16-71`, BIOS `V1.14` 정확히 일치(대소문자 제외) + 알려진 프로필 + AC 확인 시에만 추가 활성화한다. `--force`로 플래그 적용 대상을 넓히지 않는다. 트레이/CLI/부팅 작업은 같은 함수를 사용한다. 선택자 쓰기 및 리드백 → LM 켜기(`uiOutput=0` 필요) → 선택자 재확인. 이미 같은 모드여도 적용한다. LM 쓰기가 실패하면 모드는 이미 바뀔 수 있으며 성공으로 보고하지 않는다.
- `probe`, `status`, `mode get`, 배터리 조작은 LM을 바꾸지 않는다. `self-test --confirm-write`는 모드만 왕복하며 복구 불가한 상태에서는 쓰지 않는다. 일반 빌드는 EC에 접근하지 않는다. 즉 성공 응답은 **요청 수락 및 모드 확인**이며 LM이나 RPM을 직접 읽었다는 뜻이 아니다.
- 명령 종료 후에도 플래그는 유지한다. 정품 QA가 종료되거나 펌웨어가 초기화되면 AC에서 원하는 모드를 다시 적용한다. AC 분리 시 자동으로 해제하는 감시 루프는 없다. `fan release`는 QA 서비스가 실행 중이 아닐 때만 플래그를 끄고 모드 유지 여부를 확인한다. 이전 플래그를 읽어 자동 복원하는 기능은 아니다. 다음 AC 모드 설정이나 부팅 작업이 다시 활성화할 수 있다.
- `candidate` 빌드 SHA-256 `6DAFED54CDD47AF5D9556777D12008AFCB34DE1B63E12752947EDA8BD311AD55`. 이후 전력 경고 문구만 추가한 최종 EXE SHA-256 `CF8CAF85701B7D5DB0BC3B1D34115B67D6820828B55DFDD670FB74CE1F04FC7B`. 최종 EXE로 무부하 Performance 재선택 → Silent → Normal → Performance 각각 `LMEN=1`, 위 표와 일치하는 Intel 정책, 해제 후 `LMEN=0`을 확인했다. `cargo test` 14개 통과, `cargo clippy --all-targets -- -D warnings` 통과.
- 실험 종료 시 원래의 Performance `0x00060300`, `LMEN=0`, 충전 제한 80%, QA/CC 설정 파일 및 서비스 시작 유형을 확인했다. 임시 AcerSense 패키지와 측정용 드라이버 패키지는 제거했다. 설치된 AcerLight와 예약 작업은 변경하지 않았다.

관리자 PowerShell에서 **수정 빌드**로 재현할 때:

```powershell
.\AcerLight.exe probe | Out-Host
.\AcerLight.exe mode set normal | Out-Host
.\tools\Read-SwiftPolicy.ps1  # 이 기기 전용, Intel IPF GET만 사용. 실전력/RPM 측정 아님
.\AcerLight.exe fan release | Out-Host  # 필요 시: 모드는 유지하고 LM만 해제
```

---

## 8. 12월 20일 추가 검증: 최대 팬속·전력 한도 천장 및 USB-C PD 실측

두 개의 독립 검증(ACPI/EC/레지스터 추적 및 Intel IPF/DPTF·지속 방열·USB-C PD 검증)으로 `SFG16-71` V1.14의 물리 천장과 추가 전력 해제 실효성을 확인했다. 모든 임시 측정 드라이버·설정은 실험 후 원복했다.

### 8.1 최대 팬속과 수동 100% 고정 경로 부재

- `Performance + LM=1` 고부하에서 양쪽 팬(`C1FR`/`G1FR`)은 자동 제어 상단인 **`8,000 / 8,000 RPM`**까지 도달했다(부하 약 40~42초 차 동시 도달).
- ACPI 23개 테이블(`DSDT`/`SSDF`/`SSDH`)·`AcerQAAgent` 1.4.38/1.4.50·`GDDV` 정적 분석 및 `EsifExecutePrimitive` 전수 조회 결과, 임의 시점에 100% PWM을 고정하는 안전한 경로는 확인되지 않았다:
  - `DSDT`의 `DUTY`는 EC 팬 PWM이 아니라 Intel `CCLK`(SystemIO `0x1810`) CPU 클럭 스로틀링 필드다.
  - `FANG`/`FANW`는 AML 전체에서 정의 1회뿐이며 안전한 인덱스·범위·자동 복귀 규격이 없다.
  - `AcerQAAgent`의 `GetFanControlCapability`(`0x107`/`0x307`)는 `DustDefender` 경로이며 이 기기에서는 bits 31:24 = `0`(미지원)이다.
  - `GDDV`의 `pwm100` 테이블은 미사용 Intel 레퍼런스 분기(`PLID=0x1B`, `H_EC.TFN1` 미존재)에만 들어 있으며, `EsifExecutePrimitive` 팬 GET/SET(`84~87`)은 7개 인스턴스 모두 `0x964`(`ESIF_E_PRIMITIVE_NOT_FOUND_IN_DSP`)를 반환했다.

### 8.2 전력 한도 계층 (`MSR` vs `MMIO` vs `IPF` vs `LM=0`)

- `MSR 0x610`, `MCHBAR+0x59A0`(`45/82 W`, `Tau 56 s`), `MSR 0x601`(`PL4 = 155 W`), `MSR 0x1A2`(`TCC = 0/8°C`), cTDP(`45/35/65 W`) 모두 하드웨어 잠금 해제(`LOCK = 0`) 상태다.
- Intel PUNIT은 `min(MSR, MMIO)`를 적용한다. `EsifExecutePrimitive SET_RAPL_POWER_LIMIT(130/0)`은 `rc=0`으로 수락되지만 **`MSR 0x610`만 기록하고 `MCHBAR+0x59A0`(`45 W`)는 변경하지 않는다.** 따라서 드라이버리스 WMI SET이나 MSR 단독 상향(`50~60 W`)으로는 장기 45 W 벽을 넘을 수 없다(반면 `MSR < MMIO` 하향인 `20~35 W`는 즉시 반영).
- Windows 11 25H2에서 Intel DTT 정책 엔진은 `ipfsvc`/`dptftcs` 서비스가 아니라 **`WUDFHost.exe` UMDF2 드라이버 호스트**(`ipf_umdf2.dll`, `dptf.dll` 및 4개 정책 DLL)에서 실행된다. 두 Windows 서비스를 중지해도 모드 전환 시 `MCHBAR+0x59A0`과 `TCC` 갱신이 그대로 동작한다.
- `0x64F` 하위 16비트 양성 대조(`MSR PL1 20 W` 하향 → `0400`, `MSR PL2 32/38 W` 대조 → `0800`, `ipfsvc` 중지 대조): `LM=0`의 35 W 캡은 `ipfsvc`와 무관하게 동작하는 별도 **PL2 계열 플랫폼 상한(`0x64F` bit 11)**임을 확인했다.

### 8.3 지속 부하·열저항 천장 실측 (`Performance + LM=1`, 12T)

| 조건 (`Performance + LM=1`, AC) | 소비전력 (`PKG`) | `EffMHz` | `C1FR / G1FR` RPM | `TCPU / EC` °C | `0x64F` 하위 | 비고 |
|---|---:|---:|---:|---:|---|---|
| 일반 12T 부스트 (`30~42s`) | **`50.15 W`** | **`4,209`** | **`8,000 / 7,910`** | `92.7 / 93.4` | `1000` (Turbo Max) | 올코어 터보 100% (`P 4.5 / E 3.4 GHz`), 열 스로틀 0 |
| 일반 12T 평형 (`44~55s`, Tau 소진 후) | **`44.88 W`** | **`4,079`** | **`7,982 / 7,947`** | **`89.2 / 90.5`** | `0400` (`PKG_PL1`) | 최대 터보의 **96.9%**, 열 스로틀 0 (`SEN3 57°C`) |
| 대조: `Normal + LM=1` (`16~30s`) | `44.73 W` | `4,016` | `5,793 / 4,781` | `91.7 / 92.0` | `0002` (TCC 92°C) | 낮은 팬속·`TCC=92°C`로 열 스로틀 발생 |
| 진성 256-bit AVX2 FMA 12T (`0~7s`) | **`67.12 W`** | `4,102` | 상승 중 | **`100 / 100`** | `0002` (TjMax) | PL2(`82 W`) 버스트 실재 확인, 수 초 만에 100°C 도달 |

- `GDDV`의 `IH6ST_Performance_H45`는 `PL1MIN = PL1MAX = 45 W`로 정의되어 있어 `SEN3`가 올라가도 DPTF가 `PL1`을 45 W 아래로 낮추지 않는다.
- `8,000 / 8,000 RPM` 열포화 기준 열저항은 $R_{\text{th,die-SEN3}} \approx 0.718\ ^\circ\text{C/W}$, 외기 25°C 기준 $R_{\text{th,amb}} \approx 1.431\ ^\circ\text{C/W}$로 **지속 방열 한계가 약 `49 W`(@95°C) / `52~54 W`(@100°C)**다. 이미 `45 W`에서 최대 올코어 클럭의 96.9%가 나오므로, 커널 MMIO 쓰기로 45 W를 초과 해제하는 기능은 실익 대비 발열·보안 리스크가 커서 `AcerLight`에 도입하지 않는다.

### 8.4 USB-C PD 케이블 A/B 검증 (60 W vs 100 W) 및 EC 배터리 텔레메트리 특성

동일한 100 W PD 충전기 단독 포트에서 `BatteryControl`을 임시 `100%`로 열어 고속충전(`+26~27 W`)을 유도한 채 `Performance + LM=1` 12T(`~49 W`) 부하를 인가해 케이블별 차이를 확인했다.

| 연결 조건 (`BatteryControl=100%` 임시) | 유휴 충전 (`BPC0`) | `~49 W` 부하 중 `BPC0` | 부하 중 `BPV0` | `UcmCx ChargingState` | 판정 |
|---|---:|---:|---:|---:|---|
| 기존 케이블 (3A/E-Marker 불량 추정) | `+26.2 ~ +27.3 W` | **`-0.73 ~ -1.88 W` (방전)** | `12,874 → 12,227 mV` | `3` (`SlowCharging`) | 벽면 유입 `~60–65 W` 한계 (`67 W` AVX2 시 `-15.5 W` 방전) |
| **USB4 5A E-Marker 케이블** | `+26.0 ~ +26.9 W` | **`+24.90 ~ +25.82 W` (동시 충전)** | **`12,876 → 12,888 mV`** | `0` (해소) | 벽면 유입 **`~90 W`+**, 풀로드 중 배터리 방전 0 |

- **EC 배터리 텔레메트리 오표시 확인 (`DSDT BAT1._BST`)**: AC 연결 중 벽면 입력 부족으로 하이브리드 방전(`EC BAC0 < 0`)이 일어나도 Acer EC V1.14는 `BST0`를 `0x02(Charging)`로 유지하고 `_BST`가 `abs(BAC0)`를 반환한다. 이로 인해 Windows `root\WMI:BatteryStatus`가 배터리 방전을 양수 `ChargeRate`로 오표시한다. 또한 `EC 0x04 ADAP = 4`는 60 W와 100 W 협상 양쪽에서 동일하게 관측되었다.

### 8.5 유휴(무부하) 팬속 실측 및 `Auto (Normal <-> Performance)` 실기 검증 (v1.2.0)

AC 유휴(`PKG 2.4~6.1 W`, `TCPU 34~37°C`, `SEN3 30~31°C`) 상태에서 모드별 실제 팬 RPM을 1분간 대조했다.

| 유휴 모드 (`AC`, `34~37°C`) | `C1FR / G1FR` RPM | 비고 |
|---|---:|---|
| `Performance + LM=1` | **`3,061 / 3,529~3,571`** | 34°C 완전 무부하에서도 EC 하한으로 상시 회전 |
| **`Normal + LM=1`** | **`0 / 0`** | 전환 2초 내 완전 정지(무소음) |
| `Silent + LM=1` | **`0 / 0`** | 완전 정지 유지 |
| `Silent + LM=0` | `0 → 3,260 / 3,191` (`EC 38°C`) | `LM=0`이면 38°C에서 오히려 회전 시작 |

이 실측을 바탕으로 `AcerLight` v1.2.0에 드라이버리스 **`Auto (Normal <-> Performance)`** 모드(`src/auto.rs`, `GetSystemTimes` + `root\WMI:EsifDeviceInformation` 패키지 전력·온도, 2초 주기)를 구현하고 `AcerLight_Tray` 상주 상태에서 실기 검증했다:

- **유휴**: `Normal + LM=1`, `0 / 0 RPM` 유지 (`36°C`).
- **1.2초 단기 12T 스파이크**: 승격 미발생 (`Normal` 유지, 오탐 0).
- **지속 12T 부하**: `Auto: Normal -> Performance [sustained load (CPU 100%, 52.1W, 73C)]` 자동 승격 확인.
- **부하 종료 후 쿨다운**: `Performance` 팬으로 60°C 이하까지 냉각 후 16초 안정화 뒤 `Auto: Performance -> Normal [idle/cool (CPU 2%, 5.4W, 41C)]` 자동 복귀, 이어 `0 / 0 RPM` 완전 정지 확인.
- **크로스세션 CLI 동기화 & 오버헤드**: `FindFirstChangeNotificationW` + `MsgWaitForMultipleObjects`로 Session 0 CLI(`mode set` / `auto on`)가 Session 1 트레이에 즉시 반영됨을 확인. 87초 연속 감시·전환 시험 동안 `AcerLight.exe` CPU 사용량 `+0.032 s` (`~0.04%`), 워킹셋 `2.76 MB`.
