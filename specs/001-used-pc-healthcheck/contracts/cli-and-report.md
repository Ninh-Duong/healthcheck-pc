# Interface & Report Contracts: `healthcheck-pc`

**Feature:** `001-used-pc-healthcheck`  
**Scope:** CLI Flags, Interactive CMD/Terminal Menu `[0–9]`, JSON Report Schema, HTML Report Security Contract, và SHA-256 Fingerprint Contract.

---

## 1. CLI Contract (`std::env::args()`)

### Usage
```text
healthcheck-pc [OPTIONS]
```

### Supported Flags
| Flag | Values | Default | Behavior |
|---|---|---|---|
| `--quick` | *(boolean)* | `false` | Bỏ qua vòng lặp Menu; chạy ngay Full Forensic Scan, in tóm tắt ra Terminal và thoát (`exit 0` nếu không có lỗi chạy). |
| `--export <fmt>` | `html`, `json`, `both` | *(none)* | Tự động xuất biên bản sau khi quét (kết hợp với `--quick` hoặc đặt định dạng xuất mặc định). Tên tệp: `healthcheck-report-YYYYMMDD-HHMMSS.{html,json}` tại thư mục hiện hành. |
| `--no-elevate` | *(boolean)* | `false` | (Windows) Tắt tự động bật hộp thoại UAC; chạy trực tiếp ở quyền hiện tại (dùng cho test tự động, môi trường bị khóa UAC, hoặc khi người bán không muốn cấp Admin). |
| `--help`, `-h` | *(boolean)* | `false` | In hướng dẫn sử dụng ngắn gọn và thoát (`exit 0`). |

### Exit Codes
- `0`: Thành công (kể cả khi kết luận máy là `Caution` hoặc `Critical`, hoặc khi hạ cấp Non-Admin an toàn).
- `1`: Lỗi tham số CLI không hợp lệ (in thông báo lỗi + gợi ý `--help` ra `stderr`).
- `2`: Lỗi I/O nghiêm trọng không thể ghi file biên bản người dùng yêu cầu (`--export`).

### Windows UAC Flow Contract
1. Khi chạy trên Windows:
   - Nếu có `--help` → in help và thoát ngay (không hỏi UAC).
   - Nếu không có `--no-elevate` và `!is_windows_admin()`:
     - Thử nâng quyền qua `Start-Process -Verb RunAs` truyền nguyên vẹn các cờ người dùng đã nhập (kèm bảo vệ chống lặp vô hạn bằng biến môi trường nội bộ `HEALTHCHECK_ELEVATION_ATTEMPTED=1`).
     - Nếu người dùng bấm **Yes** → cửa sổ mới mở với quyền Administrator, tiến trình cũ thoát `0`.
     - Nếu người dùng bấm **No** (hoặc UAC thất bại) → tiến trình cũ KHÔNG thoát, in banner vàng: `[!] Chạy chế độ Non-Admin — Một số mục sâu (Event Log, Storage Reliability) có thể bị giới hạn.` và tiếp tục bình thường.

---

## 2. Interactive Terminal Menu Contract (`[0–9]` + `↑/↓ + Enter`)

Giao diện tiêu đề luôn hiển thị:
- Tên công cụ + Phiên bản (`healthcheck-pc v0.1.0`)
- Hệ điều hành & kiến trúc (`Windows 11 x86_64` / `macOS arm64`)
- Trạng thái quyền (`[ADMIN]` màu xanh hoặc `[NON-ADMIN - GIỚI HẠN]` màu vàng)
- Trạng thái phiên quét gần nhất (`Chưa quét` hoặc `Điểm: XX/100 — <Verdict>`)

### Menu Entries
| Key | Menu Label | Action & Contract |
|---|---|---|
| `[1]` | **Quét Pháp Y Toàn Diện (Full Forensic Scan)** | Chạy thu thập toàn bộ 5 trụ cột, chấm điểm, hiển thị bảng tổng quan + Cờ đỏ + Gợi ý thương lượng. |
| `[2]` | **Xem Chi Tiết Cấu Hình, GPU, EDID & Bảo Mật / MDM** | Hiển thị chi tiết CPU, từng khe RAM, GPU + Code 43, EDID màn hình, MDM/`/etc/hosts`/Autopilot/Computrace/KMS. (Tự quét nếu chưa có dữ liệu.) |
| `[3]` | **Xem Chi Tiết Pin, Cổng Sạc & Ổ Cứng S.M.A.R.T** | Hiển thị Pin (mWh, % chai, chu kỳ, mV, Watts), đối chiếu chéo SSD vs Pin, S.M.A.R.T ổ cứng & trạng thái `smartctl`. |
| `[4]` | **Xem Lịch Sử Lỗi 30 Ngày & Ngoại Vi / Wi-Fi** | Hiển thị `Kernel-Power 41`, `BugCheck 1001`/Minidump, `WHEA-Logger`, `Kernel Panic`, cảnh báo OS `< 7 ngày`, lỗi Device Manager & Wi-Fi RSSI. |
| `[5]` | **Stress Test Thực Chiến (CPU 100% + RAM 256MB)** | Hỏi người dùng chọn `[1] 30 giây` hoặc `[2] 60 giây` (`[0]` hủy); hiển thị tiến trình mỗi giây; cập nhật `report.stress` và chấm lại điểm tổng. |
| `[6]` | **Test Tốc Độ Ổ Cứng Nhanh (256MB — Opt-in)** | Hiển thị xác nhận rõ sẽ ghi tạm `256MB` và tự xóa sạch bằng RAII; đo Write/Read MB/s và cập nhật `report.disk_bench`. |
| `[7]` | **Test Loa (Trái / Phải / Bass Sweep 90–180Hz)** | Sinh file WAV Stereo + Bass Sweep trong `temp_dir()`, phát lần lượt qua trình phát gốc OS và xóa file tạm sau khi phát xong. |
| `[8]` | **Test Phím Nhanh (CMD) & Mở Suite HTML 4-trong-1 Offline** | Sub-menu chọn: `[1] Test phím nhanh trong CMD (ESC x2 thoát)` hoặc `[2] Mở Trang HTML Offline 4-trong-1 trên trình duyệt (Màn hình 7 màu + Hz, Full Bàn phím + Key Chatter <35ms, Webcam & Mic, Touchpad/Chuột)`. |
| `[9]` | **Xuất Biên Bản HTML / JSON (Kèm SHA-256)** | Hỏi định dạng `[1] HTML (tự chứa, in PDF)`, `[2] JSON`, `[3] Cả hai`; ghi file vào thư mục hiện hành và in đường dẫn + mã `SHA-256`. |
| `[0]` | **Thoát** | Khôi phục trạng thái Terminal sạch sẽ và thoát `exit 0`. |

---

## 3. JSON Report Schema Contract

File `.json` là serialize trực tiếp của `AuditReport` (định dạng `serde_json::to_string_pretty` để dễ đọc):

```json
{
  "schema_version": "1.0.0",
  "tool_version": "0.1.0",
  "timestamp_utc": "2026-12-20T08:00:00Z",
  "os_name": "Windows",
  "os_version": "Windows 11 Pro 23H2",
  "arch": "x86_64",
  "is_admin": true,
  "scan_duration_ms": 1450,
  "specs": { "...": "..." },
  "security": { "...": "..." },
  "battery": { "...": "..." },
  "storage": { "...": "..." },
  "stability": { "...": "..." },
  "peripherals": { "...": "..." },
  "stress": null,
  "disk_bench": null,
  "scoring": {
    "total_score": 88,
    "verdict": "Excellent",
    "verdict_label": "RẤT TỐT / ĐÁNG MUA",
    "veto_triggered": false,
    "pillars": [
      { "name": "Cấu hình & Ngoại vi", "weight": 20.0, "score": 20.0, "max_score": 20.0, "status": "PASS" }
    ],
    "flags": [],
    "negotiation_tips": []
  },
  "notes": [],
  "sha256": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
}
```

---

## 4. SHA-256 Tamper-Evident Fingerprint Contract

1. **Algorithm:** FIPS 180-4 `SHA-256`, xuất chuỗi hex 64 ký tự chữ thường (`[0-9a-f]{64}`).
2. **Canonical Input Computation:**
   - Tạo bản sao `AuditReport` với trường `sha256 = String::new()` (chuỗi rỗng `""`).
   - Serialize bằng `serde_json::to_string(&canonical_report)` (compact JSON, thứ tự trường cố định theo khai báo struct Rust).
   - Tính `sha256_hex(canonical_json.as_bytes())` và gán kết quả vào `report.sha256`.
3. **Verification Procedure:**
   - Bất kỳ ai nhận file `.json` đều có thể đặt lại `"sha256": ""`, nén compact theo đúng thứ tự trường struct và tính lại `SHA-256` để đối chiếu xem điểm số, cờ đỏ hay thông số phần cứng có bị sửa tay hay không.
   - File `.html` in rõ mã `SHA-256` ở cả header badge và footer verification block, khớp 100% với bản `.json` của cùng phiên quét.

---

## 5. HTML Report & Offline 4-in-1 Suite Security Contract

1. **Zero External Resources:** Cả Biên bản HTML và Trang HTML Tester 4-trong-1 KHÔNG chứa bất kỳ thẻ `<link href="http...">`, `<script src="http...">` hay font ngoài nào; hoạt động 100% khi máy ngắt Wi-Fi.
2. **Mandatory XSS Escaping (`html_escape`):**
   - Bắt buộc thoát 5 ký tự trên mọi chuỗi động trong Biên bản HTML:
     - `&` → `&amp;`
     - `<` → `&lt;`
     - `>` → `&gt;`
     - `"` → `&quot;`
     - `'` → `&#39;`
   - Kiểm chứng bằng unit test chuyên biệt với payload `<script>alert("xss")</script>'&` nhúng trong tên máy, SSID Wi-Fi và tên thiết bị lỗi.
3. **Print / PDF Friendly:** Biên bản HTML bao gồm `@media print` CSS để người mua/shop bấm `Ctrl+P` → *Save as PDF* cho ra bản in rõ ràng, không vỡ bảng, giữ màu badge trạng thái.
