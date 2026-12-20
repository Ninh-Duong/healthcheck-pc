# Project Constitution — `healthcheck-pc`

**Version:** 1.0.0  
**Effective Date:** 2026-12-20  
**Scope:** Toàn bộ mã nguồn, đặc tả, thiết kế và quy trình kiểm định của công cụ pháp y & kiểm định PC/Laptop cũ `healthcheck-pc` (Windows & macOS).

---

## Article I — Ponytail (Full) Minimalism & Zero-Bloat Architecture

1. **Single Crate, Zero Workspace Bloat:** Dự án chỉ tồn tại dưới dạng **1 Rust binary crate duy nhất** (`Cargo.toml` + `src/`). Cấm tách workspace đa crate hoặc tạo thư viện nội bộ khi chưa có sản phẩm thứ hai thực sự dùng chung.
2. **Strict External Dependency Ceiling (Tối đa 3 direct crates):**
   - Chỉ được phép khai báo tối đa **3 direct dependencies**: `crossterm`, `serde`, `serde_json`.
   - Mọi tính năng khác PHẢI ưu tiên **Rust `std` và công cụ gốc của hệ điều hành (Native OS Tools)**:
     - CLI arguments: `std::env::args()` (không thêm `clap`).
     - Đa luồng & Stress Test: `std::thread`, `std::sync` (không thêm `tokio` / `rayon`).
     - Băm chống sửa đổi biên bản: Thuật toán `SHA-256` chuẩn FIPS 180-4 viết thuần Rust (~55–65 dòng, 0 dependency).
     - Âm thanh test loa: Bộ sinh file `WAV PCM 16-bit Stereo` viết thuần Rust (~40–50 dòng) + trình phát gốc OS (`System.Media.SoundPlayer` trên Windows, `afplay` trên macOS).
     - Mở giao diện HTML: Lệnh gốc OS (`cmd /C start` trên Windows, `open` trên macOS).
3. **File Complexity Budget (`< 400 LOC`):** Mỗi file mã nguồn trong `src/` PHẢI giữ dưới **400 dòng code thực tế** (không tính fixture JSON test dài nếu có thể tách gọn hoặc tối giản fixture). Nếu một module có xu hướng phình to, phải rà soát loại bỏ mã dư thừa trước khi nghĩ tới tách file.
4. **No Speculative Abstractions (YAGNI):** Không định nghĩa `trait` chỉ có 1 implementation, không tạo Factory/Strategy/Plugin framework giả định cho Linux/tương lai xa. Mọi rẽ nhánh giữa Windows và macOS dùng `#[cfg(target_os = "...")]` trực tiếp, rõ ràng, dễ đọc.

---

## Article II — Read-Only Safety Invariant (Bất Biến An Toàn Máy Khách)

1. **Zero Permanent Footprint:** `healthcheck-pc` chạy trực tiếp trên máy của người bán/người mua (thường từ USB portable). Công cụ TUYỆT ĐỐI KHÔNG cài đặt phần mềm, không chỉnh sửa Registry, không thay đổi cấu hình hệ thống, không sửa `/etc/hosts`, không kích hoạt/tắt dịch vụ OS, và không gửi dữ liệu ra Internet (100% Offline).
2. **Scoped Write Exceptions:** Chỉ được phép ghi tệp ra đĩa trong 3 tình huống minh bạch sau:
   - **Biên bản người dùng chủ động xuất** (`--export html|json` hoặc chọn mục xuất báo cáo trong Menu).
   - **Tệp tạm giao diện / âm thanh thử nghiệm** (trang HTML Tester 4-trong-1, file WAV Stereo/Bass Sweep) lưu tại thư mục tạm của hệ điều hành (`std::env::temp_dir()`).
   - **Opt-in 256MB Quick Disk Speed Test:** Chỉ chạy khi người dùng chủ động kích hoạt bài test tốc độ ổ cứng. Tệp benchmark 256MB BẮT BUỘC được bọc trong struct RAII cài `Drop` (`TempBenchFile`) để đảm bảo tự động xóa sạch ngay khi kết thúc, gặp lỗi, hoặc bị ngắt giữa chừng.
3. **Graceful Privilege Degradation:** Trên Windows, công cụ tự đề nghị nâng quyền Administrator (UAC) để đọc đủ cảm biến phần cứng/nhật ký sự kiện. Nếu người dùng từ chối UAC hoặc chạy với `--no-elevate`, công cụ PHẢI chạy tiếp an toàn ở chế độ Non-Admin, hiển thị banner cảnh báo rõ ràng và đánh dấu các mục thiếu quyền là `Unavailable/Skipped` — TUYỆT ĐỐI KHÔNG crash và KHÔNG báo lỗi giả (false positive).

---

## Article III — Subprocess Discipline & Hard Timeouts

1. **Batched OS Queries:** Hạn chế tối đa số lần spawn tiến trình con. Trên Windows gom truy vấn CIM/WMI/Registry/EventLog vào **1 script PowerShell duy nhất** có `try/catch` độc lập cho từng hạng mục (lỗi 1 mục không làm gãy cả phiên quét) và ép xuất UTF-8 JSON. Trên macOS gom `system_profiler -json` kết hợp `ioreg`, `profiles` và `smartctl` (nếu có).
2. **Mandatory Hard Timeouts:** Mọi lệnh gọi tiến trình hệ điều hành PHẢI chạy qua bộ bao `run_cmd_timeout` có giới hạn thời gian cứng (mặc định 10–25 giây tùy lệnh). Nếu hết thời gian, PHẢI chủ động `kill()` tiến trình con để không bao giờ treo terminal của người dùng.
3. **No Flash Console Windows:** Trên Windows, mọi lệnh con chạy ngầm (`powershell`, `smartctl`, `net`, `dsregcmd`) PHẢI thiết lập cờ `CREATE_NO_WINDOW` (`0x08000000`) để tránh nhấp nháy cửa sổ CMD phụ.
4. **Defensive Parsing:** Dữ liệu từ OS/phần cứng luôn được xem là đầu vào không đáng tin cậy (thiếu trường, null, ký tự điều khiển, bảng mã lạ, máy Desktop không có Pin). Bộ parser không được `unwrap()` trên dữ liệu ngoài.

---

## Article IV — Security, Integrity & XSS Prevention

1. **100% XSS-Safe HTML Generation:** Mọi chuỗi dữ liệu động đọc từ hệ điều hành, BIOS, EDID, tên ổ cứng, tên thiết bị PnP, tên Wi-Fi SSID hoặc nhật ký lỗi trước khi nhúng vào Biên bản HTML PHẢI đi qua hàm `html_escape` chuẩn (`&`, `<`, `>`, `"`, `'`). Không ngoại lệ.
2. **Tamper-Evident Report Fingerprint:** Mọi biên bản HTML và JSON xuất ra đều đính kèm chữ ký kiểm chứng **`SHA-256`** tính trên payload JSON chuẩn hóa (canonical serialization không chứa chính trường chữ ký) để người mua và người bán có thể đối chiếu tính toàn vẹn của biên bản.
3. **No Secret Exfiltration:** Không in hoặc lưu khóa bản quyền đầy đủ nếu không cần thiết (chỉ hiển thị trạng thái kích hoạt & kênh OEM/Retail/KMS và tối đa 5 ký tự cuối nếu cần đối chiếu), không thu thập mật khẩu, không gửi telemetry.

---

## Article V — Centralized Hardware Calibration Knobs

1. **Single Source of Truth for Thresholds:** Toàn bộ ngưỡng cảnh báo, ngưỡng nguy hiểm, trọng số chấm điểm và luật đối chiếu chéo (ví dụ: Battery `< 80%` / `< 65%`, Cycle `> 500` / `> 800`, SSD Wear `> 50%` / `> 80%`, SSD `< 50h`, Fresh OS `< 7 ngày`, Throttling `> 15%` / `> 25%`, Battery Sag `>= 5%`, Key Chatter `< 35ms`) PHẢI được tập trung tại cấu trúc hằng số `Thresholds` duy nhất trong `src/models.rs`.
2. **No Magic Numbers in Logic:** Cấm rải các con số ngưỡng cứng (hardcoded numbers) trong `scoring.rs`, `ui.rs`, `report.rs` hay `stress.rs`. Mọi thay đổi hiệu chỉnh thực tế chỉ cần sửa tại 1 nơi duy nhất và chạy lại unit test.
3. **Hard Red-Flag Veto Invariant:** Điểm số trung bình (0–100) KHÔNG BAO GIỜ được phép che lấp lỗi chí mạng. Khi có bất kỳ **Hard Red Flag** nào (MDM active, `/etc/hosts` bypass, Find My active, Computrace active, GPU Code 43, S.M.A.R.T failing, RAM bit error, WHEA/Panic nghiêm trọng), kết luận PHẢI bị ép về `Critical` (`KHÔNG NÊN MUA`).

---

## Article VI — Mandatory 5-Axis Code Review & Quality Gate

Trước khi bất kỳ Vertical Slice nào được coi là hoàn tất, mã nguồn PHẢI vượt qua đồng thời **Kiểm tra Tự động** (`cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo build --release`) và **Cổng 5-Axis Code Review + Ponytail Gate**:

| Trục Review | Tiêu chí bắt buộc |
|---|---|
| **1. Correctness** | Logic chấm điểm, Hard Veto, Cross-check, giải mã EDID/S.M.A.R.T, xử lý lỗi/edge case (Desktop không pin, Non-Admin, thiếu `smartctl`, UTF-8 lỗi) đều có unit test fixture chứng minh. |
| **2. Readability & Simplicity (Ponytail)** | Không vượt quá 3 crate, mỗi file `< 400 LOC`, không abstraction thừa, luồng dữ liệu thẳng hàng, thông điệp tiếng Việt rõ ràng dễ hiểu cho người không chuyên. |
| **3. Architecture** | Tách biệt rõ giữa `models` (dữ liệu + ngưỡng), `platform` (thu thập OS + parser thuần để test chéo OS), `scoring` (thuật toán chấm điểm/gợi ý), `stress`, `sha256`, `report`, `ui`. |
| **4. Security** | 100% XSS escaping trong HTML, không command injection (dùng `Command::arg` thay vì nối chuỗi shell), read-only invariant, RAII `Drop` cleanup cho file benchmark 256MB, hard timeout chống treo. |
| **5. Performance** | Thời gian quét đầy đủ mục tiêu `< 3s` nhờ gom batch OS query, stress test phản hồi tiến độ từng giây không khóa cứng UI, binary release gọn nhẹ (`opt-level = "s"`, `lto = true`, `strip = true`). |
