# Executable Tasks (Vertical Slices): `healthcheck-pc`

**Feature:** `001-used-pc-healthcheck`  
**Inputs:** [spec.md](spec.md), [plan.md](plan.md), [data-model.md](data-model.md), [research.md](research.md), [contracts/cli-and-report.md](contracts/cli-and-report.md), [constitution.md](../../.specify/memory/constitution.md)  
**Execution Discipline:** Triển khai tuần tự theo từng **Vertical Slice**; mỗi cổng review bắt buộc kiểm tra **Ponytail (Full)** (`<= 3 crates`, `< 400 LOC/file`, 0 abstraction thừa) và **5-Axis Code Review** (`Correctness`, `Readability/Simplicity`, `Architecture`, `Security`, `Performance`).

---

## Slice 1 — Foundation, Data Model & Tamper-Evident Crypto (`T001`–`T003`)

- [x] **T001** Khởi tạo project scaffolding tại root:
  - Tạo `Cargo.toml` (edition 2021, đúng 3 direct crates: `crossterm = "0.28"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, release profile tối ưu dung lượng `opt-level = "s"`, `lto = true`, `strip = true`, `codegen-units = 1`).
  - Tạo `.gitignore` (bỏ qua `/target`, `healthcheck-report-*.html`, `healthcheck-report-*.json`).
  - Xác minh `cargo check` biên dịch sạch.
- [x] **T002** Xây dựng `src/models.rs` (`< 350 LOC`):
  - Cài đặt đầy đủ toàn bộ structs/enums khớp 100% `data-model.md` (`AuditReport`, `SpecsForensics`, `RamSlot`, `GpuInfo`, `DisplayEdid`, `SecurityForensics`, `BatteryForensics`, `StorageForensics`, `DiskInfo`, `StabilityForensics`, `PeripheralForensics`, `ProblemDevice`, `StressTestResult`, `DiskBenchResult`, `ScoreSummary`, `PillarScore`, `RedFlag`, `Severity`, `Verdict`).
  - Tập trung toàn bộ hằng số hiệu chỉnh vào cấu trúc `Thresholds` (không magic numbers rải rác).
  - Thêm unit test serialization/deserialization round-trip.
- [x] **T003** Xây dựng `src/sha256.rs` (`< 140 LOC`):
  - Cài đặt thuật toán `SHA-256` chuẩn FIPS 180-4 thuần Rust (0 dependency ngoài) và hàm `sign_report(&mut AuditReport)` + `verify_report(&AuditReport) -> bool` theo hợp đồng canonical JSON (`sha256 == ""`).
  - Thêm unit tests đối chiếu đủ bộ vector chuẩn NIST (`""`, `"abc"`, multi-block 448-bit, và 1,000,000 ký tự `'a'`) cùng test phát hiện sửa dữ liệu báo cáo.

---

## Slice 2 — Scoring Engine, Hard Red-Flag Veto & Cross-Checks (`T004`)

- [x] **T004** Xây dựng `src/scoring.rs` (`< 380 LOC`):
  - Cài đặt chấm điểm 5 trụ cột tổng 100 điểm, tự động chuẩn hóa trọng số khi `battery.present == false` (Desktop PC).
  - Cài đặt đầy đủ 8 luật **Hard Red-Flag Veto** (`RF_MDM_ENROLLED`, `RF_MDM_HOSTS_BYPASS`, `RF_FIND_MY_LOCK`, `RF_COMPUTRACE_ACTIVE`, `RF_GPU_CODE_43`, `RF_STORAGE_FAILING`, `RF_RAM_BIT_ERROR`, `RF_HARDWARE_CRASH_LOOP`) ép kết luận `Verdict::Critical`.
  - Cài đặt các luật **Đối chiếu chéo**:
    - SSD `>= 1500h` & Pin `<= 20 cycles` → cảnh báo nghi vấn thay pin / reset mạch BMS.
    - Năm SX màn hình EDID mới hơn năm BIOS `> 2 năm` → cảnh báo nghi vấn đã thay màn hình.
    - OS cài mới `< 7 ngày` → cảnh báo vàng nguy cơ xóa lịch sử lỗi.
    - SSD `< 50h` → cảnh báo ổ mới thay.
    - Đang sạc `< 10W` khi pin `< 85%` → cảnh báo IC sạc / củ sạc yếu.
  - Sinh danh sách **Gợi ý thương lượng giá (`negotiation_tips`)** tiếng Việt cụ thể theo từng lỗi.
  - Viết unit tests bắt buộc: máy 92 điểm + MDM `/etc/hosts` hoặc GPU Code 43 → bị ép `Critical`; Desktop không pin đạt `100/100`; SSD 10,000h vs Pin 5 cycles; Fresh OS `< 7 ngày`.

> **Gate 1 (Ponytail + 5-Axis Review):** Xác minh `cargo test` & `cargo clippy --all-targets -- -D warnings` pass 100%, không vượt LOC, mọi ngưỡng đều lấy từ `Thresholds`.

---

## Slice 3 — Platform Core, Portable `smartctl` & Windows/macOS Forensics (`T005`–`T007`)

- [x] **T005** Xây dựng `src/platform/mod.rs` (`< 350 LOC`):
  - Cài đặt `run_cmd_timeout(program, args, timeout)` dùng thread + channel, có `kill()` cưỡng bức khi hết giờ và bật `CREATE_NO_WINDOW (0x08000000)` trên Windows.
  - Cài đặt bộ dò tìm `smartctl` portable (`<exe_dir>`, `<exe_dir>/bin/`, `PATH`, `/opt/homebrew/bin/smartctl`, `/usr/local/bin/smartctl`) và parser JSON chung `parse_smartctl_json(&str)` dùng cho cả Windows & macOS.
  - Cài đặt helper mở trình duyệt (`cmd /C start` trên Win, `open` trên Mac), phát file WAV (`System.Media.SoundPlayer` trên Win, `afplay` trên Mac), định dạng timestamp UTC từ `std::time::SystemTime` (không cần crate `chrono`), và hàm điều phối `collect_report()`.
  - Unit tests cho `parse_smartctl_json` (NVMe Apple Silicon fixture: TBW, % used, hours, temp, media errors) và test hard timeout.
- [x] **T006** Xây dựng `src/platform/windows.rs` (`< 390 LOC`):
  - Cài đặt `is_windows_admin()` (`net session`) và `try_elevate_uac()` (`Start-Process -Verb RunAs`, chống vòng lặp qua biến môi trường nội bộ, hạ cấp an toàn khi người dùng bấm No).
  - Cài đặt **1 script PowerShell Batch duy nhất** (`-NoProfile -NonInteractive -ExecutionPolicy Bypass`, UTF-8, `try/catch` từng hạng mục) thu thập: System/BIOS/OS InstallDate, CPU, từng khe RAM, GPU + Code 43, EDID `WmiMonitorID`, Battery (`BatteryStaticData`, `BatteryFullChargedCapacity`, `BatteryCycleCount`, `BatteryStatus` mW/mV), Storage (`Get-PhysicalDisk` + `Get-StorageReliabilityCounter`), Security (`dsregcmd`, `Enrollments`/`AutopilotPolicyCache`, `rpcnet*`, TPM/SecureBoot/BitLocker, KMS vs OEM via `SoftwareLicensingProduct`), Stability 30 ngày (`Kernel-Power 41`, `BugCheck 1001`, Minidump count, `WHEA-Logger 17/18/19`), Peripherals (`Win32_PnPEntity` `ConfigManagerErrorCode != 0`, `netsh wlan show interfaces`).
  - Tách riêng hàm thuần `parse_windows_payload(&str, is_admin)` + giải mã byte mảng EDID (mã hãng 3 ký tự, mã panel, năm/tuần SX).
  - Viết unit tests bằng JSON fixture Windows thực tế (EDID decode, Code 43, KMS 180d vs OEM, Autopilot/Computrace, Battery Watts, 30d crashes).
- [x] **T007** Xây dựng `src/platform/macos.rs` (`< 390 LOC`):
  - Cài đặt thu thập trên macOS: 1 lệnh gom `system_profiler ... -json`, `ioreg -rn AppleSmartBattery`, `profiles status -type enrollment`, đọc `/etc/hosts` tìm domain MDM Apple bị chặn, `csrutil status`, `fdesetup status`, `nvram -p` (`fmm-mobileme-token-FMM`), quét `/Library/Logs/DiagnosticReports` 30 ngày (`*.panic` & `*.ips` `bug_type: 210`), kiểm tra `/var/db/.AppleSetupDone`, kết hợp `smartctl -a -j disk0` nếu có.
  - Tách riêng hàm thuần `parse_macos_payload(...)` và `detect_hosts_mdm_bypass(&str)` để chạy kiểm thử chéo ngay trên Windows.
  - Viết unit tests bằng fixture MacBook Apple Silicon thực tế (`ioreg` battery/adapter Watts, `/etc/hosts` MDM bypass, Find My token, kernel panics, `smartctl` merge).

> **Gate 2 (Ponytail + 5-Axis Review):** Kiểm tra không có `unwrap()` trên dữ liệu OS, không command injection, hard timeout đầy đủ, unit test cả Windows & macOS đều xanh.

---

## Slice 4 — Practical Stress Test & Opt-in RAII Disk Benchmark (`T008`)

- [x] **T008** Xây dựng `src/stress.rs` (`< 320 LOC`):
  - **CPU + RAM 256MB Stress Test (`30s` / `60s`):** Spawn `std::thread::available_parallelism()` worker threads; chia vùng nhớ `256MB` ghi/đọc kiểm chứng mẫu bit `0xAA55AA55...` / `0x55AA55AA...` kết hợp vòng lặp tính toán CPU nặng; callback báo cáo tiến độ mỗi giây; tính `% Throttling` (thông lượng 5s đầu vs 5s cuối); đọc snapshot Pin (`%` & `mV`) trước và sau tải.
  - **Opt-in Quick Disk Speed Test (`256MB`):** Bọc file tạm trong struct `TempBenchFile` cài `Drop` đảm bảo luôn `remove_file` kể cả khi gặp lỗi ghi/đọc hoặc panic; đo tốc độ Ghi tuần tự (`sync_all`) và Đọc tuần tự MB/s.
  - Viết unit tests cho bộ kiểm chứng bit RAM (pass & phát hiện bit flip) và test đảm bảo RAII `Drop` xóa sạch file tạm kể cả trong luồng unwind/early-return.

---

## Slice 5 — Tamper-Evident Reports & Offline 4-in-1 Interactive HTML Suite (`T009`–`T010`)

- [x] **T009** Xây dựng trình sinh **Biên bản HTML & JSON** trong `src/report.rs` (phần 1):
  - Cài đặt `html_escape(&str) -> String` thoát đủ 5 ký tự (`&`, `<`, `>`, `"`, `'`).
  - Xuất `.json` chuẩn theo `contracts/cli-and-report.md` và `.html` tự chứa đẹp mắt (không tài nguyên ngoài, `@media print` tối ưu in/lưu PDF, hiển thị Điểm tổng, Verdict, Red Flags, Gợi ý thương lượng, bảng chi tiết 5 trụ cột, Stress/Disk Bench nếu có, và mã `SHA-256`).
  - Unit tests xác minh XSS payload bị vô hiệu hóa 100% và file HTML chứa đúng mã `SHA-256` khớp với JSON.
- [x] **T010** Tích hợp **Trang HTML Offline Tester 4-trong-1** trong `src/report.rs` (phần 2, giữ tổng file `< 390 LOC`):
  - Sinh file HTML 100% offline gồm 4 tab tương tác:
    1. **Màn hình:** 7 màu toàn màn hình (Đen/Trắng/Đỏ/Xanh lá/Xanh dương/Xám/Gradient) + đo tần số quét Hz thực tế bằng `requestAnimationFrame`.
    2. **Bàn phím:** Full layout phân biệt `ShiftLeft`/`ShiftRight`, `ControlLeft`/`ControlRight`, `AltLeft`/`AltRight` qua `KeyboardEvent.code` + bộ phát hiện **Key Chatter `< 35ms`**.
    3. **Webcam & Micro:** Live video preview kèm độ phân giải thực tế + WebAudio live waveform meter + nút Ghi âm & Phát lại.
    4. **Touchpad & Chuột:** Kiểm tra nút Trái/Giữa/Phải, cuộn chuột, vẽ vùng rê cảm ứng & cảnh báo double-click bounce.
  - Unit test xác minh HTML suite không chứa URL `http://` / `https://` ngoài và chứa đủ 4 module kiểm định.

---

## Slice 6 — Interactive Terminal UI, Stereo+Bass Audio, CMD Keyboard & CLI Entrypoint (`T011`–`T013`)

- [x] **T011** Xây dựng `src/ui.rs` (`< 380 LOC`):
  - Giao diện **Menu CMD tương tác** bằng `crossterm` hỗ trợ cả phím số `[0–9]` và mũi tên `↑/↓ + Enter`, hiển thị trạng thái OS, quyền `[ADMIN]`/`[NON-ADMIN]`, điểm quét gần nhất.
  - Bộ render bảng màu sắc rõ ràng (`PASS` xanh, `WARN` vàng, `FAIL` đỏ, `RED FLAG` nền đỏ chữ trắng nổi bật) cho từng mục `[1]`..`[4]`.
  - Bộ sinh file **WAV PCM 16-bit Stereo** thuần Rust (~45 dòng): 1.5s Loa Trái (440 Hz) → 1.5s Loa Phải (523.25 Hz) → 3.0s Bass Sweep `90–180Hz` cả hai kênh bắt loa rè; phát bằng trình phát gốc OS và dọn sạch file tạm sau khi xong.
  - Bài **Test phím nhanh trong CMD** (bọc raw mode bằng RAII guard để luôn khôi phục Terminal sạch sẽ; cảnh báo lặp `< 35ms`; bấm `ESC` 2 lần thoát).
  - Unit test kiểm tra header RIFF/WAVE PCM 16-bit Stereo và độ dài mẫu âm thanh.
- [x] **T012** Xây dựng `src/main.rs` (`< 280 LOC`):
  - Cài đặt bộ phân tích cờ dòng lệnh thuần `std::env::args()` (`--quick`, `--export html|json|both`, `--no-elevate`, `--help`/`-h`) theo `contracts/cli-and-report.md`.
  - Kích hoạt luồng **Windows Auto-UAC** khi khởi động (trừ `--help` hoặc `--no-elevate`), hạ cấp an toàn Non-Admin nếu người dùng bấm No.
  - Kết nối đầy đủ vòng lặp Menu `[0–9]` và luồng chạy nhanh `--quick`.
  - Unit tests cho CLI argument parser.
- [x] **T013** Viết `README.md` ngắn gọn, rõ ràng (cách chạy trên Windows/macOS, ý nghĩa 8 nhóm kiểm định, cách chép kèm `smartctl` trên USB, cách xác minh mã `SHA-256`).

---

## Slice 7 — Full Verification, Ponytail + 5-Axis Final Review & Convergence (`T014`–`T015`)

- [x] **T014** Chạy kiểm định tự động & kiểm thử thực tế trên máy Windows hiện tại:
  - `cargo test` (100% pass).
  - `cargo clippy --all-targets -- -D warnings` (0 warnings).
  - `cargo build --release` (kiểm tra dung lượng `< 5 MB`).
  - Chạy thực tế `.\target\release\healthcheck-pc.exe --no-elevate --quick --export both`, đo thời gian quét (`< 3.5s`), mở/kiểm tra file HTML & JSON sinh ra, đối chiếu mã `SHA-256`, xác minh 0 file benchmark rác còn sót lại.
- [x] **T015** Thực hiện **Final Ponytail + 5-Axis Code Review** & **`/speckit-converge`**, xác nhận mọi FR (`FR-001`..`FR-015`) và SC (`SC-001`..`SC-006`) đều đạt 100%, kiểm tra lại LOC của từng file `< 400`, sau đó tổng hợp báo cáo nghiệm thu.
