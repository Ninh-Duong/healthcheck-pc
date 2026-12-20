# Implementation Plan: `healthcheck-pc`

**Feature Branch:** `001-used-pc-healthcheck`  
**Date:** 2026-12-20  
**Spec:** [spec.md](spec.md) | **Constitution:** [constitution.md](../../.specify/memory/constitution.md)  
**Data Model:** [data-model.md](data-model.md) | **Research:** [research.md](research.md) | **Contracts:** [cli-and-report.md](contracts/cli-and-report.md)

---

## 1. Technical Context & Constitution Compliance Check

| Dimension | Approved Choice | Constitution Compliance |
|---|---|---|
| Language & Edition | Rust 2021, 1 single binary crate (`healthcheck-pc`) | Pass (Article I.1 — Single Crate) |
| Direct Dependencies | `crossterm = "0.28"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"` | Pass (Article I.2 — Ceiling of 3 crates) |
| Release Profile | `opt-level = "s"`, `lto = true`, `strip = true`, `codegen-units = 1` | Pass (Article VI — Compact Portable Binary) |
| OS Integration | Batched PowerShell JSON (`CREATE_NO_WINDOW`) on Windows; `system_profiler -json` + `ioreg` + `profiles` + `/etc/hosts` on macOS; shared portable `smartctl` auto-discovery | Pass (Article III — Batched Queries & Hard Timeouts) |
| File Size Budget | Every file in `src/` strictly `< 400 LOC` | Pass (Article I.3) |
| Read-Only Safety | Zero system mutation; opt-in 256MB Disk Bench wrapped in RAII `Drop` (`TempBenchFile`) | Pass (Article II) |
| Security & Integrity | Pure-Rust FIPS 180-4 `SHA-256`; 100% `html_escape` on all dynamic strings; no shell string concatenation | Pass (Article IV) |
| Thresholds | Centralized `Thresholds` constants in `src/models.rs` | Pass (Article V) |

---

## 2. Source Tree Architecture

```text
healthcheck-pc/
├── Cargo.toml                  # 1 crate, 3 direct dependencies, compact release profile
├── .gitignore                  # /target, generated reports
├── README.md                   # Hướng dẫn sử dụng nhanh & đặt smartctl portable trên USB
└── src/
    ├── main.rs                 # CLI parsing (--quick, --export, --no-elevate, --help), Windows UAC auto-elevation, menu loop
    ├── models.rs               # AuditReport & forensic structs, centralized Thresholds constants
    ├── sha256.rs               # Pure-Rust FIPS 180-4 SHA-256 + canonical report signer + NIST vector tests
    ├── scoring.rs              # 5-pillar weighted scoring, Desktop weight normalization, Hard Red-Flag Veto, cross-checks, negotiation tips
    ├── stress.rs               # 30s/60s CPU 100% + 256MB RAM bit-pattern test + throttling/battery sag; Opt-in 256MB RAII disk bench
    ├── report.rs               # XSS-safe HTML report generator + JSON exporter + 4-in-1 Offline HTML Interactive Suite
    ├── ui.rs                   # Interactive crossterm CMD Menu [0-9] & ↑/↓, color tables, WAV Stereo+Bass Sweep generator, CMD quick keyboard test
    └── platform/
        ├── mod.rs              # run_cmd_timeout (hard timeout + CREATE_NO_WINDOW), portable smartctl discovery + JSON parser, OS browser/audio launchers, OS dispatcher
        ├── windows.rs          # Admin check, UAC elevation, 1-shot batched PowerShell JSON collector + EDID decoder + pure parser & fixture tests
        └── macos.rs            # system_profiler + ioreg + profiles + /etc/hosts + DiagnosticReports collector + pure parser & Apple Silicon fixture tests
```

---

## 3. Architectural Flow

```mermaid
flowchart LR
    CLI["main.rs (CLI & Windows UAC)"] --> OS["platform/mod.rs -> windows.rs / macos.rs"]
    OS --> SMART["platform/mod.rs (Portable smartctl JSON)"]
    OS --> MODELS["models.rs (AuditReport + Thresholds)"]
    SMART --> MODELS
    STRESS["stress.rs (CPU+RAM / RAII Disk)"] --> MODELS
    MODELS --> SCORE["scoring.rs (0-100 + Hard Veto + Cross-check + Tips)"]
    SCORE --> SHA["sha256.rs (Canonical SHA-256)"]
    SHA --> UI["ui.rs (Menu CMD + Color Tables + WAV Audio + CMD Keys)"]
    SHA --> REP["report.rs (XSS-Safe HTML / JSON + 4-in-1 Offline Suite)"]
```

---

## 4. Module Responsibilities & LOC Budgets

| File | Primary Responsibility | Max LOC Target | Key Unit Tests |
|---|---|---:|---|
| `src/models.rs` | Toàn bộ struct nghiệp vụ + bảng hằng số `Thresholds` | `< 350` | Default/serialization round-trip |
| `src/sha256.rs` | FIPS 180-4 SHA-256 + `sign_report(&mut AuditReport)` | `< 140` | NIST vectors (`""`, `"abc"`, multi-block, 1M `'a'`) |
| `src/scoring.rs` | Chấm điểm 5 trụ cột, Desktop normalization, 8 luật Hard Veto, Cross-checks, Negotiation Tips | `< 380` | 92-pt + Veto → Critical; Desktop no-battery → 100; SSD 10,000h vs Battery 5 cycles; Fresh OS `< 7d` |
| `src/platform/mod.rs` | `run_cmd_timeout`, portable `smartctl` discovery + JSON parser, browser/audio OS helpers, UTC timestamp helper | `< 350` | `smartctl` NVMe JSON fixture; timeout kill test |
| `src/platform/windows.rs` | Admin check, UAC trigger, batched PowerShell JSON script, EDID decode, pure `parse_windows_payload` | `< 390` | Windows JSON fixture (EDID decode, Code 43, KMS vs OEM, Autopilot, Computrace, Battery Watts, 30d EventLog) |
| `src/platform/macos.rs` | `system_profiler` + `ioreg` + `profiles` + `/etc/hosts` + `DiagnosticReports`, pure `parse_macos_payload` | `< 390` | Apple Silicon fixtures (`ioreg` battery/adapter Watts, `/etc/hosts` MDM bypass, Find My, panics, `smartctl` merge) |
| `src/stress.rs` | 30s/60s multi-thread CPU + 256MB RAM bit-verify + throttling & battery sag; `TempBenchFile` RAII 256MB disk bench | `< 320` | RAM bit-check clean & injected-flip detection; RAII `Drop` cleanup guaranteed on panic/early return |
| `src/report.rs` | `html_escape`, HTML report template (print/PDF), JSON export, 4-in-1 Offline HTML Suite | `< 390` | XSS payload escaping test; HTML contains SHA-256; Offline suite contains 4 modules & 0 external URLs |
| `src/ui.rs` | Interactive `[0–9]` & `↑/↓` menu, color tables, pure-Rust 16-bit Stereo WAV + 90–180Hz Bass Sweep generator, CMD quick keyboard test | `< 380` | WAV RIFF/WAVE header & stereo/bass sample verification |
| `src/main.rs` | `std::env::args()` parser, Windows UAC auto-elevation + graceful fallback, `--quick` & interactive menu orchestration | `< 280` | CLI flag parser tests (`--quick`, `--export`, `--no-elevate`, invalid flag) |

---

## 5. Verification Strategy

1. **Automated Suite (`cargo test` + `cargo clippy --all-targets -- -D warnings`):**
   - Chạy toàn bộ unit tests cho cả Windows & macOS parsers, NIST SHA-256, Scoring/Veto/Cross-checks, Stress RAM bit-verify, RAII disk cleanup, XSS escaping, WAV header, CLI parser.
2. **Release Build Verification (`cargo build --release`):**
   - Xác minh không có warning, tạo duy nhất `target\release\healthcheck-pc.exe`, kiểm tra dung lượng binary (`< 5 MB`).
3. **Live Windows Smoke Test:**
   - Chạy `.\target\release\healthcheck-pc.exe --no-elevate --quick --export both` trên máy Windows hiện tại.
   - Xác minh thời gian quét `< 3.5s`, thông số phần cứng thật chính xác, xuất file `.html` & `.json` khớp `SHA-256`, kiểm tra bài sinh trang 4-in-1 Offline HTML và WAV Stereo + Bass Sweep.
4. **Mandatory Gates:**
   - Sau mỗi nhóm vertical slice, thực hiện **Ponytail Check** (<= 3 crates, < 400 LOC/file, 0 abstraction thừa) và **5-Axis Code Review** (`Correctness`, `Readability/Simplicity`, `Architecture`, `Security`, `Performance`).
