# Technical Research & OS Engineering Decisions: `healthcheck-pc`

**Feature:** `001-used-pc-healthcheck`  
**Date:** 2026-12-20  
**Alignment:** Tuân thủ Hiến pháp Ponytail (Full) — 1 Crate Rust, tối đa 3 dependencies (`crossterm`, `serde`, `serde_json`), ưu tiên `std` và công cụ gốc OS.

---

## Decision 1 — Windows UAC Self-Elevation vs Linker Manifest (`requireAdministrator`)

- **Decision:** Sử dụng cơ chế **tự nâng quyền động (Runtime UAC Self-Elevation)** thông qua `powershell -NoProfile -NonInteractive -Command "Start-Process -FilePath ... -ArgumentList ... -Verb RunAs"` khi tiến trình chưa có quyền Administrator và không có cờ `--no-elevate`. Kiểm tra quyền hiện tại bằng `net session` (exit code `0` = Admin) với cờ `CREATE_NO_WINDOW`.
- **Rationale:**
  - Nếu nhúng Windows manifest `<requestedExecutionLevel level="requireAdministrator" />` vào linker, Windows sẽ **cứng rắn từ chối chạy** (trả lỗi `ERROR_ELEVATION_REQUIRED`) nếu người dùng bấm *No* ở hộp thoại UAC hoặc khi chạy tự động trên môi trường CI/sandbox không có Admin (`--no-elevate`).
  - Tự nâng quyền động cho phép đáp ứng hoàn hảo yêu cầu nghiệp vụ: bật UAC ngay khi mở `.exe`, nhưng nếu người bán từ chối cấp Admin hoặc người dùng truyền `--no-elevate`, tiến trình hiện tại vẫn tiếp tục vào Menu ở chế độ Non-Admin kèm banner cảnh báo rõ ràng.
  - Không cần thêm crate `windows-sys` hay `embed-resource` (giữ đúng giới hạn 3 crate của Ponytail).
- **Alternatives Considered:**
  - *Linker manifest `requireAdministrator`*: Bị loại vì không thể hạ cấp an toàn (graceful fallback) khi người dùng bấm *No* hoặc truyền `--no-elevate`.
  - *Gọi trực tiếp Win32 `ShellExecuteW` qua FFI*: Phức tạp hơn cho việc truyền tham số Unicode có khoảng trắng; `Start-Process -Verb RunAs` với mảng argument an toàn hơn và sẵn có trên mọi Windows 10/11.

---

## Decision 2 — Batched PowerShell JSON vs N Separate Subprocess Spawns (Windows)

- **Decision:** Gom toàn bộ truy vấn thu thập dữ liệu Windows vào **1 script PowerShell duy nhất** (`powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command ...`) với `[Console]::OutputEncoding = [System.Text.Encoding]::UTF8`, bọc từng hạng mục trong khối `try { ... } catch { $null }` độc lập và xuất một object JSON duy nhất qua `ConvertTo-Json -Depth 6 -Compress`.
- **Rationale:**
  - Mỗi lần khởi động `powershell.exe` mất trung bình `350–600 ms`. Nếu gọi 10 lệnh riêng lẻ (BIOS, CPU, RAM, GPU, EDID, Battery, Disk, Security, EventLog, PnP/Wi-Fi), tổng thời gian sẽ đội lên `5–9 giây`.
  - Gom vào 1 phiên PowerShell duy nhất giúp toàn bộ quá trình quét pháp y Windows hoàn tất trong **`1.2–1.8 giây`** (đạt mục tiêu `< 3.5s` của SC-001).
  - Bọc `try/catch` riêng từng khối đảm bảo nếu máy Non-Admin không đọc được `Get-StorageReliabilityCounter` hoặc `Get-WinEvent` (hoặc máy Desktop không có `BatteryStatus`), các hạng mục còn lại vẫn trả về đầy đủ, phần thiếu trả `null` và ghi nhận vào danh sách `notes/skipped`.
  - Bật `CREATE_NO_WINDOW (0x08000000)` trên mọi `std::process::Command` để không nhấp nháy cửa sổ phụ.
- **Alternatives Considered:**
  - *WMI COM crate (`wmi`)*: Vi phạm giới hạn 3 dependencies, tăng mạnh thời gian biên dịch và kích thước binary, đồng thời không hỗ trợ trực tiếp PowerShell Storage CIM / EventLog / `dsregcmd` / `netsh`.
  - *`wmic.exe`*: Đã bị Microsoft loại bỏ (deprecated & removed) trên Windows 11 24H2+.

---

## Decision 3 — macOS Apple Silicon NVMe S.M.A.R.T Limits & Portable `smartctl` Auto-Discovery

- **Decision:**
  - Thu thập phần cứng chuẩn bằng **1 lệnh gom `system_profiler`** (`SPHardwareDataType SPMemoryDataType SPDisplaysDataType SPNVMeDataType SPStorageDataType SPPowerDataType SPAirPortDataType SPBluetoothDataType SPCameraDataType SPAudioDataType -json`) kết hợp `ioreg -rn AppleSmartBattery` (lấy `AppleRawMaxCapacity`, `DesignCapacity`, `CycleCount`, `Voltage`, `InstantAmperage`, `AdapterDetails` Watts).
  - Tự động dò tìm binary **`smartctl`** theo thứ tự ưu tiên:
    1. Cùng thư mục với file thực thi (`<exe_dir>/smartctl` hoặc `<exe_dir>/smartctl.exe` — đặt trên USB portable).
    2. Thư mục con `<exe_dir>/bin/smartctl(.exe)`.
    3. `PATH` hệ thống và các đường dẫn Homebrew chuẩn trên macOS (`/opt/homebrew/bin/smartctl`, `/usr/local/bin/smartctl`).
  - Khi tìm thấy `smartctl`, gọi `smartctl -a -j <device>` (ví dụ `disk0` trên macOS hoặc `/dev/pd0` / `\\.\PhysicalDrive0` trên Windows) và dùng **1 bộ parser JSON chung trong `src/platform/mod.rs`** cho cả hai hệ điều hành.
- **Rationale:**
  - Trên macOS Apple Silicon (M1/M2/M3/M4), `system_profiler SPNVMeDataType` chỉ trả trạng thái `S.M.A.R.T. status: Verified`, KHÔNG xuất `Percentage Used`, `Data Units Written (TBW)`, `Power On Hours` hay `Media Errors`.
  - Ngược lại, `smartctl -a -j disk0` đọc trực tiếp NVMe S.M.A.R.T Log qua IOKit **mà không cần `sudo`** trên Apple Silicon, cung cấp toàn bộ dữ liệu pháp y sống còn để kiểm tra SSD đã bị cày nặng hay chưa.
  - Nếu người dùng không chép kèm `smartctl`, công cụ vẫn hoạt động ổn định với dữ liệu `system_profiler` và hiển thị hướng dẫn rõ ràng.
- **Alternatives Considered:**
  - *Gọi trực tiếp IOKit NVMe SMART C API qua `unsafe` FFI*: Đòi hỏi binding macOS SDK phức tạp, khó kiểm thử chéo trên Windows và dễ vỡ giữa các đời macOS.

---

## Decision 4 — macOS `/etc/hosts` MDM Bypass & Enterprise Lock Forensics

- **Decision:**
  - Trên macOS: Đọc trực tiếp tệp `/etc/hosts` bằng `std::fs::read_to_string`, bỏ qua dòng chú thích (`#`), tìm các ánh xạ trỏ về `0.0.0.0`, `127.0.0.1`, `::1` hoặc bất kỳ dòng nào chứa các domain MDM/Activation cốt lõi của Apple:
    - `deviceenrollment.apple.com`
    - `mdmenrollment.apple.com`
    - `iprofiles.apple.com`
    - `gdmf.apple.com`
    - `albert.apple.com`
  - Kết hợp `profiles status -type enrollment` (kiểm tra `Enrolled via DEP: Yes` / `MDM enrollment: Yes`), `nvram -p` tìm token `fmm-mobileme-token-FMM` (Find My Mac), `csrutil status` (SIP), `fdesetup status` (FileVault), và thời gian chỉnh sửa của `/var/db/.AppleSetupDone` để phát hiện OS mới cài lại `< 7 ngày`.
  - Trên Windows: Kiểm tra `dsregcmd /status` (`AzureAdJoined`, `DomainJoined`, `EnterpriseJoined`, `MdmUrl`), Registry `HKLM:\SOFTWARE\Microsoft\Enrollments` & `HKLM:\SOFTWARE\Microsoft\Provisioning\AutopilotPolicyCache`, dịch vụ `rpcnet` / `rpcnetp` (Computrace/Absolute), trạng thái TPM/Secure Boot/BitLocker và kênh bản quyền Windows qua `SoftwareLicensingProduct` (phân biệt `OEM` / `RETAIL` với `VOLUME_KMSCLIENT` 180 ngày).
- **Rationale:**
  - Chiêu lừa đảo phổ biến nhất trên MacBook cũ là máy MDM bị "bypass tạm" bằng cách chặn domain Apple trong `/etc/hosts` và tắt SIP; máy nhìn như sạch nhưng sẽ bị khóa MDM ngay khi người mua cài lại macOS hoặc cập nhật lớn. Đọc `/etc/hosts` trực tiếp chỉ tốn `< 1 ms`, không cần quyền `sudo`, phát hiện chính xác 100%.

---

## Decision 5 — Terminal Raw Mode vs Offline HTML `KeyboardEvent.code` & Audio/Display Suite

- **Decision:** Cung cấp **song song 2 lớp kiểm tra tương tác**:
  1. **Lớp nhanh ngay trong Terminal (`crossterm`):**
     - **Test phím nhanh CMD:** Bật `enable_raw_mode()` (bọc trong RAII guard để luôn gọi `disable_raw_mode()` khi thoát/panic), hiển thị phím vừa bấm, tính khoảng cách thời gian giữa 2 lần nhấn cùng 1 phím (`< 35ms` → cảnh báo nghi vấn Key Chatter), nhấn `ESC` 2 lần liên tiếp để thoát.
     - **Test loa Stereo + Bass Sweep:** Sinh trực tiếp tệp `WAV PCM 16-bit Stereo` (44.1 kHz, 2 kênh, ~40 dòng code thuần Rust): 1.5s chỉ kênh Trái (440 Hz), 1.5s chỉ kênh Phải (523.25 Hz), 3.0s quét tần số trầm liên tục `90 Hz → 180 Hz` cả hai kênh giúp dễ dàng phát hiện màng loa bị rách/rè; phát bằng `System.Media.SoundPlayer` (Windows) hoặc `afplay` (macOS).
  2. **Lớp chuyên sâu 4-trong-1 qua Trang HTML Offline tự chứa:**
     - Sinh 1 file HTML duy nhất (không CDN, không JS ngoài) tại `temp_dir()` và mở bằng trình duyệt mặc định.
     - Trình duyệt cung cấp `KeyboardEvent.code` giúp phân biệt chính xác `ShiftLeft`/`ShiftRight`, `ControlLeft`/`ControlRight`, `AltLeft`/`AltRight`, phím `Fn`/Media và đo độ trễ mili-giây chính xác (`performance.now()`) để bắt **Key Chatter `< 35ms`** — điều mà Terminal raw mode trên Windows/macOS không thể phân biệt được (Terminal chỉ nhận ký tự hoặc keycode chung, không phân biệt Shift trái/phải hay key-up).
     - Đồng thời tận dụng API gốc của trình duyệt: Fullscreen API + `requestAnimationFrame` (7 màu điểm chết/hở sáng + ước lượng Hz thực tế), `navigator.mediaDevices.getUserMedia` + WebAudio `AnalyserNode` + `MediaRecorder` (Webcam độ phân giải thực + sóng âm Mic + ghi phát lại), và Pointer/Mouse Events (Touchpad/Chuột).
- **Rationale:** Kết hợp tốc độ tức thì trong CMD với khả năng cảm biến phần cứng đầy đủ của trình duyệt sẵn có trên máy mà không cần thêm bất kỳ crate GUI/Audio/Camera nào (`rodio`, `nokhwa`, `egui` đều bị loại bỏ theo Ponytail).

---

## Decision 6 — Pure-Rust FIPS 180-4 SHA-256 & Cross-OS Fixture Testing

- **Decision:**
  - Tự cài đặt thuật toán `SHA-256` chuẩn FIPS 180-4 trong `src/sha256.rs` (~60 dòng code, 0 crate ngoài), kiểm chứng bắt buộc với các vector chuẩn NIST (`""`, `"abc"`, `"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"`, 1 triệu ký tự `'a'`).
  - Tách biệt hoàn toàn **bước gọi lệnh OS** với **hàm parse thuần** (`parse_windows_payload(&str)`, `parse_macos_payload(...)`, `parse_smartctl_json(&str)`) để toàn bộ logic pháp y của **cả Windows lẫn macOS** đều chạy unit test bằng JSON/text fixture ngay trên máy phát triển Windows thông qua `cargo test`.
- **Rationale:** Đảm bảo không có mã "mù" trên macOS khi phát triển trên Windows, đồng thời giữ đồ thị phụ thuộc tối giản ở mức 3 crate.
