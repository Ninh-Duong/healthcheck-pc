# `healthcheck-pc`

A lightweight, offline, single-binary **CMD / Terminal hardware health check tool** for **Desktop PCs** and **Laptops** on **Windows** and **macOS** (Intel & Apple Silicon M1–M4).

---

## What It Does

`healthcheck-pc` runs active hardware benchmarks and OS telemetry diagnostics across every major subsystem in ~25 seconds, grading each component independently (`0–100%`) along with an overall system health percentage and a tamper-evident **SHA-256** report:

- **CPU:** Model, cores/threads, L2/L3 cache, temperature, `WHEA` hardware errors, plus Single-Core / Multi-Core & **Thermal Throttling %** benchmark.
- **RAM:** Per-slot modules, channel mode (`Dual`/`Single`/`Unified`), rated vs active clock (XMP/EXPO check), swap pressure, plus **4-Pattern Bit Integrity**, **Memory Bandwidth (`GB/s`)**, and **Latency (`ns`)** tests.
- **GPU:** True **64-bit VRAM**, driver version/date, Device Manager error codes (e.g. Code 43), 30-day **Display TDR (`Event ID 4101`)** resets, live `nvidia-smi` temp/power/PCIe, plus an offline **WebGL2 Shader Stress Test**.
- **Storage:** S.M.A.R.T status, SSD `% Wear`, `Available Spare %`, `TBW`, power-on hours, drive temperature, volume free space %, TRIM status, plus **Sequential (`MB/s`)** & **Random 4K (`IOPS` / `µs`)** benchmarks (auto-deleted temporary file).
- **Battery & Charger *(Laptop workflow)*:** Real full-charge capacity vs design capacity, cycle count, live wattage, charger wattage, and battery drain under load.
- **Board, Power & OS Stability:** 30-day `Kernel-Power 41`, `BSOD 1001` / Minidump / macOS Kernel Panic history, OS install age, TPM/SIP, Secure Boot, BitLocker/FileVault, MDM/Autopilot & license channel.
- **Network, Display & I/O:** Monitor EDID / refresh rate, Wi-Fi RSSI / link speed, Device Manager errors, stereo/bass speaker test, terminal keyboard chatter test, and a 5-tab **Offline HTML Hardware Suite** (Monitor, Keyboard, Webcam/Mic, Mouse/Touchpad, GPU WebGL2).

## What Problem It Solves

Standard OS settings hide early hardware failures until a sudden crash or data loss happens. Instead of installing 5–6 heavy utilities (CPU stress, RAM tester, CrystalDiskInfo/Mark, GPU monitor, event log viewer), `healthcheck-pc` gives everyday users and technicians **one fast, portable, bilingual (English / Vietnamese) tool** that surfaces hidden thermal throttling, failing SSD wear/spare blocks, misconfigured RAM XMP, GPU TDR resets, degraded laptop batteries, and 30-day crash history in one clean report.

---

## Quick Start (1-Click on Fresh Machine)

### Windows — Clone & Double-Click
```powershell
git clone https://github.com/Ninh-Duong/healthcheck-pc.git
cd healthcheck-pc
```
Double-click **`HealthCheck-PC.exe`** right in the repository root (compiled with static CRT — **zero Visual C++ DLLs required**):
1. Accepts or skips the Windows **UAC Administrator** prompt.
2. Shows the **Startup Loading & Setup Screen**: prepares `./reports/`, verifies OS probes, and automatically installs optional **`smartmontools` (`smartctl`)** via `winget` for deep NVMe S.M.A.R.T metrics (automatically skipped safely if offline).
3. Opens the interactive terminal menu (auto-detects **Desktop PC** vs **Laptop**; default language is **English**, press **`[L]`** to switch to **Vietnamese**).

### macOS — Clone & Double-Click
Double-click **`start-macos.command`** (or run `./start-macos.command` in Terminal). It checks/installs Rust & `smartmontools` (`brew`) if missing, builds the release binary, and launches the interactive menu.

### CLI Usage
```powershell
# Interactive startup loading screen + menu (English default)
.\HealthCheck-PC.exe

# Full part-by-part Deep Active Scan (~25s) + export HTML & JSON to ./reports/
.\HealthCheck-PC.exe --check all --export both

# Check a single component (+ active benchmark)
.\HealthCheck-PC.exe --check cpu
.\HealthCheck-PC.exe --check ram
.\HealthCheck-PC.exe --check gpu
.\HealthCheck-PC.exe --check disk
.\HealthCheck-PC.exe --check battery

# Fast 2s telemetry-only scan in Vietnamese without UAC prompt
.\HealthCheck-PC.exe --lang vi --quick --no-elevate

# Custom report directory or skip startup setup check
.\HealthCheck-PC.exe --out-dir ./my-reports --skip-setup
```

### Centralized Output Folder (`./reports/`)
All generated outputs are saved cleanly inside **`./reports/`** (ignored by Git):
- `reports/healthcheck-<profile>-<model>-<timestamp>.html` — Self-contained print/PDF report with component health cards & SHA-256 fingerprint.
- `reports/healthcheck-<profile>-<model>-<timestamp>.json` — Machine-readable full diagnostic snapshot.
- `reports/offline-hardware-suite-<profile>-<lang>.html` — 5-tab interactive browser tester (zero internet needed).

---

## Limitations Without Administrator / `sudo` Privileges

`healthcheck-pc` never crashes if you decline UAC or pass `--no-elevate`, and active CPU / RAM / Disk speed benchmarks still work normally. However, OS security boundaries restrict the following hardware probes when running as a **Standard User**:

| Diagnostic Area | Windows (Without Administrator) | macOS (Without `sudo`) |
|---|---|---|
| **Storage S.M.A.R.T Counters** | `Get-StorageReliabilityCounter` and raw `smartctl` NVMe passthrough are blocked (`Access Denied`). SSD **`% Wear`**, **`Available Spare %`**, **`TBW`**, **`Power-On Hours`**, **`Drive Temp`**, and **`Media / R/W Errors`** are unavailable (basic `Healthy` status, free space %, TRIM, and Seq/4K benchmarks still work). | Apple Silicon built-in NVMe `smartctl` works **without `sudo`**. External USB/SATA raw SMART probes may require `sudo`. |
| **30-Day Crash & Hardware Logs** | Hardened `System` / `WHEA-Logger` Event Log ACLs and `%SystemRoot%\Minidump` may block reading **`Kernel-Power 41`**, **`BSOD 1001`**, **`WHEA`**, and **`Display TDR 4101`** history (`log_access_limited` flag is shown). | User crash logs work normally; root-owned entries under `/Library/Logs/DiagnosticReports` may be skipped without `sudo`. |
| **Security & Firmware Probes** | `Confirm-SecureBootUEFI`, `Get-BitLockerVolume` / `manage-bde`, `Get-Tpm`, and `HKLM:\SOFTWARE\Microsoft\Enrollments` require Administrator → reported as `Unknown (requires Admin)`. | `profiles`, `/etc/hosts`, `csrutil`, `fdesetup`, and `nvram` work **without `sudo`**. |

> **Tip:** For a complete Windows diagnostic, click **Yes** on the UAC prompt when launching `HealthCheck-PC.exe`.

---

## Build & Repackage from Source

Requires Rust (`rustup` / `cargo`). `Cargo.toml` uses only **3 direct crates** (`crossterm`, `serde`, `serde_json`).

```powershell
# Run tests, strict lints, static-CRT release build, and update ./HealthCheck-PC.exe
.\scripts\package-release.ps1
```

Or manually:
```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

---

## Hướng Dẫn Nhanh Tiếng Việt

- **Công cụ làm gì?** Kiểm tra sức khỏe **từng bộ phận** (CPU, RAM, GPU, Ổ cứng, Pin Laptop, Main/Nguồn/OS, Mạng/Màn hình/Loa/Phím) hoặc **quét tổng thể ~25 giây**, trả về **% sức khỏe từng phần** + báo cáo HTML/JSON có chữ ký **SHA-256** chống sửa đổi.
- **Cách dùng trên máy mới (1 chạm):** Clone repo về và bấm đúp **`HealthCheck-PC.exe`** ngay thư mục gốc (không cần cài Visual C++ hay Rust). Màn hình **Loading** sẽ tự chuẩn bị thư mục `./reports/` và tự cài gói đọc sâu ổ cứng `smartmontools` (nếu máy không có mạng sẽ tự bỏ qua an toàn). Bấm phím **`[L]`** trong Menu để chuyển sang **Tiếng Việt**, phím **`[P]`** để chuyển **Desktop PC ↔ Laptop**.
- **Thư mục lưu kết quả:** Toàn bộ báo cáo HTML, JSON và bộ test trình duyệt Offline được gom gọn trong **`./reports/`**.
- **Lưu ý khi KHÔNG chạy bằng quyền Administrator (Windows):** Công cụ vẫn chạy bình thường và test được tốc độ CPU/RAM/Ổ cứng, nhưng Windows sẽ **chặn đọc sâu** các mục sau:
  1. **S.M.A.R.T ổ cứng:** Không đọc được `% hao mòn (Wear)`, `Available Spare %`, `TBW`, số giờ chạy, nhiệt độ và lỗi đọc/ghi (chỉ hiện trạng thái cơ bản & dung lượng trống).
  2. **Nhật ký lỗi 30 ngày:** Có thể không đọc được lịch sử sập nguồn `Kernel-Power 41`, màn hình xanh `BSOD 1001`, lỗi phần cứng `WHEA` và reset driver màn hình `TDR 4101`.
  3. **Bảo mật & Firmware:** `Secure Boot`, `BitLocker`, `TPM` và nhánh Registry `MDM/Enrollments` sẽ báo `Unknown (requires Admin)`.
