# Data Model & Scoring Specification: `healthcheck-pc`

**Feature:** `001-used-pc-healthcheck`  
**Target Source File:** `src/models.rs` (entities & `Thresholds`) + `src/scoring.rs` (scoring, veto, cross-checks, negotiation tips).  
**Serialization:** `serde::{Serialize, Deserialize}` — dùng chung cho nội bộ, xuất JSON, sinh biên bản HTML và tính chữ ký `SHA-256`.

---

## 1. Core Entity Hierarchy

```mermaid
classDiagram
    class AuditReport {
        +String schema_version
        +String tool_version
        +String timestamp_utc
        +String os_name
        +String os_version
        +String arch
        +bool is_admin
        +u64 scan_duration_ms
        +SpecsForensics specs
        +SecurityForensics security
        +BatteryForensics battery
        +StorageForensics storage
        +StabilityForensics stability
        +PeripheralForensics peripherals
        +Option~StressTestResult~ stress
        +Option~DiskBenchResult~ disk_bench
        +ScoreSummary scoring
        +Vec~String~ notes
        +String sha256
    }

    AuditReport *-- SpecsForensics
    AuditReport *-- SecurityForensics
    AuditReport *-- BatteryForensics
    AuditReport *-- StorageForensics
    AuditReport *-- StabilityForensics
    AuditReport *-- PeripheralForensics
    AuditReport *-- StressTestResult
    AuditReport *-- DiskBenchResult
    AuditReport *-- ScoreSummary
    ScoreSummary *-- PillarScore
    ScoreSummary *-- RedFlag
```

---

## 2. Entity Definitions & Validation Rules

### 2.1 `AuditReport`
| Field | Type | Validation / Invariant |
|---|---|---|
| `schema_version` | `String` | Cố định `"1.0.0"` |
| `tool_version` | `String` | Lấy từ `env!("CARGO_PKG_VERSION")` |
| `timestamp_utc` | `String` | Định dạng ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) |
| `os_name` | `String` | `"Windows"` hoặc `"macOS"` |
| `os_version` | `String` | Phiên bản OS đầy đủ (vd: `"Windows 11 Pro 23H2"`, `"macOS 15.2"`) |
| `arch` | `String` | `std::env::consts::ARCH` (`"x86_64"`, `"aarch64"`) |
| `is_admin` | `bool` | `true` nếu chạy quyền Admin (Windows) hoặc root (macOS) |
| `scan_duration_ms` | `u64` | Tổng thời gian thu thập dữ liệu (ms) |
| `specs` | `SpecsForensics` | Bắt buộc |
| `security` | `SecurityForensics` | Bắt buộc |
| `battery` | `BatteryForensics` | Bắt buộc (`present = false` cho Desktop) |
| `storage` | `StorageForensics` | Bắt buộc |
| `stability` | `StabilityForensics` | Bắt buộc |
| `peripherals` | `PeripheralForensics` | Bắt buộc |
| `stress` | `Option<StressTestResult>` | `None` nếu chưa chạy Stress Test |
| `disk_bench` | `Option<DiskBenchResult>` | `None` nếu chưa chạy opt-in Disk Speed Test |
| `scoring` | `ScoreSummary` | Kết quả chấm điểm, Veto, cờ cảnh báo & gợi ý thương lượng |
| `notes` | `Vec<String>` | Ghi chú các mục bị giới hạn quyền (`Non-Admin`), timeout hoặc thiếu `smartctl` |
| `sha256` | `String` | 64 ký tự hex chữ thường; tính trên canonical JSON khi `sha256 == ""` |

---

### 2.2 `SpecsForensics`
| Field | Type | Description |
|---|---|---|
| `manufacturer` | `String` | Hãng máy (Apple, Dell, Lenovo, ASUS...) |
| `model` | `String` | Mã model máy |
| `serial_number` | `Option<String>` | Số serial hệ thống |
| `bios_version` | `Option<String>` | Phiên bản BIOS/UEFI hoặc Boot ROM |
| `bios_year` | `Option<u16>` | Năm phát hành BIOS (dùng đối chiếu năm SX màn hình EDID) |
| `cpu_name` | `String` | Tên CPU đầy đủ |
| `cpu_cores_physical` | `Option<u32>` | Số nhân vật lý |
| `cpu_cores_logical` | `u32` | Số luồng logic |
| `cpu_max_mhz` | `Option<u32>` | Xung nhịp tối đa danh định (MHz) |
| `ram_total_gb` | `f64` | Tổng dung lượng RAM (GB) |
| `ram_slots` | `Vec<RamSlot>` | Chi tiết từng khe RAM (`slot`, `capacity_gb`, `speed_mhz`, `manufacturer`, `part_number`, `memory_type`) |
| `gpus` | `Vec<GpuInfo>` | Danh sách GPU (`name`, `vram_mb`, `driver_version`, `error_code: Option<u32>`, `has_code_43: bool`) |
| `displays` | `Vec<DisplayEdid>` | Danh sách màn hình (`manufacturer_id`, `product_code`, `panel_name`, `manufacture_year: Option<u16>`, `manufacture_week: Option<u8>`, `resolution`, `refresh_rate_hz: Option<u32>`) |

---

### 2.3 `SecurityForensics`
| Field | Type | Description |
|---|---|---|
| `mdm_enrolled` | `Option<bool>` | Windows Autopilot/Intune/MDM hoặc macOS DEP/MDM |
| `mdm_details` | `Option<String>` | Chi tiết nguồn phát hiện MDM/Autopilot/AzureAD |
| `mdm_hosts_bypass_detected` | `bool` | `true` nếu `/etc/hosts` chặn domain MDM của Apple |
| `mdm_blocked_domains` | `Vec<String>` | Danh sách domain Apple bị chặn trong `/etc/hosts` |
| `computrace_active` | `Option<bool>` | Windows `rpcnet` / `rpcnetp` service/binary detected |
| `find_my_active` | `Option<bool>` | macOS `fmm-mobileme-token-FMM` active |
| `sip_enabled` | `Option<bool>` | macOS System Integrity Protection |
| `secure_boot_enabled` | `Option<bool>` | Windows UEFI Secure Boot |
| `tpm_present` | `Option<bool>` | Windows TPM 2.0/1.2 presence |
| `disk_encryption_enabled` | `Option<bool>` | Windows BitLocker hoặc macOS FileVault |
| `windows_activation_channel` | `Option<String>` | `"OEM"`, `"Retail"`, `"KMS_180D"`, `"Unlicensed"`, `"Unknown"` |
| `windows_license_partial_key` | `Option<String>` | Tối đa 5 ký tự cuối (không bao giờ lưu full key) |

---

### 2.4 `BatteryForensics`
| Field | Type | Description |
|---|---|---|
| `present` | `bool` | `false` trên Desktop PC |
| `design_capacity_mwh` | `Option<u64>` | Dung lượng thiết kế (mWh; trên Mac quy đổi hoặc dùng mAh tỷ lệ chuẩn) |
| `full_charge_capacity_mwh` | `Option<u64>` | Dung lượng sạc đầy hiện tại |
| `health_pct` | `Option<f64>` | `full / design * 100.0` (giới hạn hiển thị `0.0..=110.0`) |
| `wear_pct` | `Option<f64>` | `max(0.0, 100.0 - health_pct)` |
| `cycle_count` | `Option<u32>` | Số chu kỳ sạc |
| `charge_pct` | `Option<f64>` | Phần trăm pin hiện tại |
| `voltage_mv` | `Option<u32>` | Điện áp hiện tại (mV) |
| `charge_rate_watts` | `Option<f64>` | Công suất sạc/xả tức thời (Watts; dương = đang sạc, âm = đang xả) |
| `adapter_watts` | `Option<u32>` | Công suất củ sạc đang cắm (Watts, chủ yếu từ macOS `AdapterDetails`) |
| `is_charging` | `Option<bool>` | Trạng thái đang cắm sạc |

---

### 2.5 `StorageForensics` & `DiskInfo`
| Field | Type | Description |
|---|---|---|
| `smartctl_path` | `Option<String>` | Đường dẫn `smartctl` tìm thấy (nếu có) |
| `drives` | `Vec<DiskInfo>` | Danh sách ổ đĩa vật lý |

`DiskInfo`:
- `name: String`, `model: String`, `serial: Option<String>`, `interface_type: String` (`NVMe`, `SATA`, `USB`, `Unknown`), `media_type: String` (`SSD`, `HDD`, `Unknown`)
- `size_gb: f64`
- `smart_source: String` (`"WindowsCIM"`, `"smartctl"`, `"macOS_SystemProfiler"`)
- `smart_passed: Option<bool>` (`false` → Hard Red Flag)
- `wear_pct: Option<u8>` (`Percentage Used`, `0..=100+`)
- `temperature_c: Option<i32>`
- `power_on_hours: Option<u64>`
- `tbw_tb: Option<f64>` (Total Bytes Written quy đổi sang TB)
- `media_errors: Option<u64>` (`> 0` → Hard Red Flag)
- `read_errors_uncorrected: Option<u64>`, `write_errors_uncorrected: Option<u64>`

---

### 2.6 `StabilityForensics`
| Field | Type | Description |
|---|---|---|
| `lookback_days` | `u32` | Mặc định `30` |
| `os_install_date` | `Option<String>` | Ngày cài đặt OS (ISO-8601) |
| `os_install_age_days` | `Option<u32>` | Số ngày kể từ lúc cài OS (`< 7` → Fresh OS Wipe Warning) |
| `kernel_power_41_count` | `Option<u32>` | Số lần sập nguồn đột ngột (Windows) |
| `bsod_bugcheck_count` | `Option<u32>` | Số lần BugCheck 1001 (Windows) |
| `minidump_count` | `Option<u32>` | Số file trong `%SystemRoot%\Minidump` (Windows) |
| `whea_error_count` | `Option<u32>` | Số lỗi phần cứng `WHEA-Logger 17/18/19` (Windows) |
| `kernel_panic_count` | `Option<u32>` | Số file `*.panic` / `*.ips` `bug_type: 210` trong 30 ngày (macOS) |
| `recent_events` | `Vec<String>` | Tối đa 5 dòng tóm tắt sự cố gần nhất (phục vụ đối chứng) |

---

### 2.7 `PeripheralForensics`
| Field | Type | Description |
|---|---|---|
| `problem_devices` | `Vec<ProblemDevice>` | Thiết bị có `ConfigManagerErrorCode != 0` (`name`, `pnp_class`, `error_code`) |
| `wifi_adapter` | `Option<String>` | Tên card Wi-Fi |
| `wifi_ssid` | `Option<String>` | Tên mạng đang kết nối (nếu có) |
| `wifi_signal_pct` | `Option<u8>` | % sóng Wi-Fi (Windows) |
| `wifi_rssi_dbm` | `Option<i32>` | Cường độ sóng dBm (macOS / quy đổi) |
| `camera_detected` | `Option<bool>` | Phát hiện Webcam |
| `audio_devices` | `Vec<String>` | Thiết bị âm thanh phát hiện được |
| `bluetooth_detected` | `Option<bool>` | Phát hiện Bluetooth |

---

### 2.8 `StressTestResult` & `DiskBenchResult`
- `StressTestResult`:
  - `duration_secs: u32` (`30` hoặc `60`)
  - `threads_used: u32`
  - `ram_tested_mb: u32` (`256`)
  - `ram_bit_errors: u64` (`> 0` → Hard Red Flag)
  - `throughput_first_5s: f64`, `throughput_last_5s: f64`, `throttling_pct: f64` (`max(0.0, (first - last) / first * 100.0)`)
  - `battery_start_pct: Option<f64>`, `battery_end_pct: Option<f64>`, `battery_drop_pct: Option<f64>`
  - `voltage_start_mv: Option<u32>`, `voltage_end_mv: Option<u32>`, `voltage_drop_mv: Option<i32>`
- `DiskBenchResult`:
  - `size_mb: u32` (`256`)
  - `target_dir: String`
  - `write_mb_s: f64`
  - `read_mb_s: f64`
  - `temp_cleaned: bool` (bắt buộc `true`)

---

### 2.9 `ScoreSummary`, `PillarScore`, `RedFlag`, `Severity`, `Verdict`
- `Severity`: `Info`, `Warn`, `Fail`, `HardVeto`
- `Verdict`: `Excellent`, `Good`, `Caution`, `Critical`
- `PillarScore`: `name: String`, `weight: f64`, `score: f64`, `max_score: f64`, `status: String` (`"PASS"`, `"WARN"`, `"FAIL"`, `"N/A"`)
- `RedFlag`: `code: String`, `severity: Severity`, `pillar: String`, `title: String`, `detail: String`
- `ScoreSummary`:
  - `total_score: u8` (`0..=100`)
  - `verdict: Verdict`
  - `verdict_label: String` (VD: `"RẤT TỐT / ĐÁNG MUA"`, `"KHÔNG NÊN MUA (CỜ ĐỎ CHÍ MẠNG)"`)
  - `veto_triggered: bool`
  - `pillars: Vec<PillarScore>`
  - `flags: Vec<RedFlag>`
  - `negotiation_tips: Vec<String>`

---

## 3. Centralized `Thresholds` Table (`src/models.rs`)

| Constant Name | Value | Meaning / Action |
|---|---|---|
| `BATTERY_HEALTH_WARN_PCT` | `80.0` | `< 80%` → `Warn` (Pin chai vừa, thương lượng trừ tiền thay pin) |
| `BATTERY_HEALTH_CRIT_PCT` | `65.0` | `< 65%` → `Fail` (Pin chai nặng, cần thay ngay) |
| `BATTERY_CYCLE_WARN` | `500` | `> 500` chu kỳ → `Warn` |
| `BATTERY_CYCLE_CRIT` | `800` | `> 800` chu kỳ → `Fail` |
| `BATTERY_CROSSCHECK_MIN_SSD_HOURS` | `1500` | Ngưỡng giờ chạy SSD tối thiểu để kích hoạt đối chiếu Pin |
| `BATTERY_CROSSCHECK_MAX_CYCLES` | `20` | SSD `>= 1500h` & Pin `<= 20` cycles → `Warn` nghi vấn pin thay mới / reset mạch |
| `CHARGER_LOW_WATTS_WARN` | `10.0` | Đang cắm sạc nhưng công suất nạp `< 10W` khi pin `< 85%` → `Warn` nghi IC sạc / củ sạc yếu |
| `SSD_WEAR_WARN_PCT` | `50` | `> 50%` → `Warn` |
| `SSD_WEAR_CRIT_PCT` | `80` | `> 80%` → `Fail` |
| `SSD_WEAR_VETO_PCT` | `95` | `>= 95%` → `HardVeto` (Ổ sắp hết tuổi thọ) |
| `SSD_TEMP_WARN_C` | `60` | `> 60°C` → `Warn` |
| `SSD_TEMP_CRIT_C` | `70` | `> 70°C` → `Fail` |
| `SSD_NEW_DRIVE_SUSPECT_HOURS` | `50` | `< 50h` → `Warn` (Ổ cứng rất mới, có thể vừa thay ổ) |
| `EDID_PANEL_YEAR_DIFF_WARN` | `2` | Năm SX màn hình EDID mới hơn năm BIOS `> 2 năm` → `Warn` nghi vấn màn hình đã thay |
| `OS_FRESH_INSTALL_DAYS` | `7` | `< 7 ngày` → `Warn` (OS mới cài lại, có thể che lịch sử lỗi cũ) |
| `STABILITY_LOOKBACK_DAYS` | `30` | Cửa sổ quét sự cố 30 ngày |
| `CRASH_WARN_COUNT` | `1` | `>= 1` BSOD/Panic hoặc `>= 2` Kernel-Power 41 → `Warn` |
| `CRASH_VETO_COUNT` | `3` | `>= 3` BSOD/Kernel Panic trong 30 ngày → `HardVeto` |
| `WHEA_VETO_COUNT` | `3` | `>= 3` lỗi `WHEA-Logger` trong 30 ngày → `HardVeto` |
| `STRESS_RAM_MB` | `256` | Kích thước vùng nhớ RAM kiểm thử bit |
| `STRESS_THROTTLE_WARN_PCT` | `15.0` | `> 15%` tụt hiệu năng → `Warn` |
| `STRESS_THROTTLE_CRIT_PCT` | `25.0` | `> 25%` tụt hiệu năng → `Fail` (Cần vệ sinh/trét keo tản nhiệt) |
| `STRESS_BATTERY_SAG_WARN_PCT` | `5.0` | Sụt `>= 5%` pin trong phiên stress → `Warn` |
| `STRESS_BATTERY_SAG_MV_WARN` | `400` | Sụt `>= 400 mV` dưới tải → `Warn` (Cell pin yếu/nội trở cao) |
| `DISK_BENCH_SIZE_MB` | `256` | Dung lượng file benchmark tạm (RAII Drop cleanup) |
| `KEY_CHATTER_MS` | `35` | Lặp cùng 1 phím `< 35ms` → Cảnh báo Key Chatter |
| `WIFI_SIGNAL_WARN_PCT` | `50` | `< 50%` sóng Wi-Fi → `Warn` |
| `WIFI_RSSI_WARN_DBM` | `-75` | `< -75 dBm` → `Warn` |
| `CMD_TIMEOUT_SECS` | `20` | Hard timeout mặc định (PS batch: `25s`, `smartctl`: `10s`) |

---

## 4. Scoring Weights & Hard Red-Flag Veto Rules

### 4.1 Pillar Weights (Total = 100)
| Pillar | Laptop Weight | Desktop Weight (No Battery) | Key Inputs |
|---|---:|---:|---|
| 1. Specs & Peripherals | `20` | `23.53` | GPU Code 43, EDID cross-check, Device Manager errors, Wi-Fi RSSI |
| 2. Security & Anti-Fraud | `25` | `29.41` | MDM/Autopilot, `/etc/hosts` bypass, Computrace, Find My, SIP/BitLocker/KMS |
| 3. Storage & S.M.A.R.T | `20` | `23.53` | S.M.A.R.T status, Wear %, Media errors, Temp, `< 50h` suspect |
| 4. Battery & Charging | `15` | `0.00 (N/A)` | Health %, Cycles, Charger Watts, SSD-vs-Battery cross-check |
| 5. Stability & Stress | `20` | `23.53` | 30-day BSOD/WHEA/KP41/Panic, Fresh OS `< 7d`, Stress RAM/Throttle/Sag |

*(Công thức chuẩn hóa cho Desktop: `normalized_weight = base_weight * (100.0 / 85.0)`, điểm tổng làm tròn `round()` trong `0..=100`.)*

### 4.2 Hard Red-Flag Veto Table (Ép `Verdict::Critical` bất kể điểm số)
| Code | Trigger Condition | Negotiation / Action Message |
|---|---|---|
| `RF_MDM_ENROLLED` | `security.mdm_enrolled == Some(true)` | Dừng giao dịch — Máy đang dính quản lý doanh nghiệp (MDM/Autopilot/Intune), có nguy cơ bị khóa từ xa. |
| `RF_MDM_HOSTS_BYPASS` | `security.mdm_hosts_bypass_detected == true` | Dừng giao dịch — Phát hiện chặn domain MDM Apple trong `/etc/hosts` (máy Mac bypass MDM, sẽ khóa lại khi cài OS). |
| `RF_FIND_MY_LOCK` | `security.find_my_active == Some(true)` | Yêu cầu chủ cũ thoát hoàn toàn iCloud / tắt Find My Mac trước khi giao tiền. |
| `RF_COMPUTRACE_ACTIVE` | `security.computrace_active == Some(true)` | Dừng giao dịch — Phát hiện dịch vụ Computrace/Absolute (khóa chống trộm cấp BIOS). |
| `RF_GPU_CODE_43` | Bất kỳ GPU nào có `has_code_43 == true` | Dừng giao dịch — Card đồ họa báo lỗi Code 43 (thường do hỏng chip GPU hoặc VRAM). |
| `RF_STORAGE_FAILING` | `smart_passed == Some(false)` HOẶC `media_errors > 0` HOẶC `wear_pct >= 95` | Ổ cứng có dấu hiệu hỏng vật lý/hết tuổi thọ — Bắt buộc trừ tiền thay SSD mới hoặc từ chối máy. |
| `RF_RAM_BIT_ERROR` | `stress.ram_bit_errors > 0` | RAM lỗi bit dưới tải — Nguy cơ cao gây màn hình xanh/hỏng dữ liệu; cần test lại từng thanh RAM hoặc từ chối máy. |
| `RF_HARDWARE_CRASH_LOOP` | `whea_error_count >= 3` HOẶC `bsod_bugcheck_count >= 3` HOẶC `kernel_panic_count >= 3` | Máy có lịch sử lỗi phần cứng WHEA / BSOD / Kernel Panic lặp lại nhiều lần trong 30 ngày qua. |

### 4.3 Verdict Mapping
- `veto_triggered == true` OR `total_score < 50` → `Verdict::Critical` (`"KHÔNG NÊN MUA / DỪNG GIAO DỊCH"`)
- `total_score >= 85` AND `0` `Fail` flags → `Verdict::Excellent` (`"RẤT TỐT / ĐÁNG MUA"`)
- `total_score >= 70` → `Verdict::Good` (`"KHÁ / CÂN NHẮC MUA"`)
- `total_score >= 50` → `Verdict::Caution` (`"CẦN THƯƠNG LƯỢNG / KIỂM TRA KỸ"`)
