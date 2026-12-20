# Quickstart & Acceptance Verification Guide: `healthcheck-pc`

**Feature:** `001-used-pc-healthcheck`  
**Audience:** Developer & Reviewer kiểm tra nhanh từ build tới nghiệm thu thực tế trên Windows và macOS.

---

## 1. Build & Automated Quality Checks

```powershell
# 1. Chạy toàn bộ unit tests (bao gồm cả fixture Windows & macOS, NIST SHA-256, Veto, XSS, RAII, WAV)
cargo test

# 2. Kiểm tra lint nghiêm ngặt (0 warnings)
cargo clippy --all-targets -- -D warnings

# 3. Biên dịch bản Release portable 1 file duy nhất
cargo build --release
```

Kiểm tra kích thước binary và số lượng direct dependencies:
- File đầu ra (Windows): `target\release\healthcheck-pc.exe` (mục tiêu `< 5 MB`).
- `Cargo.toml` chỉ có đúng 3 dependencies: `crossterm`, `serde`, `serde_json`.

---

## 2. Chế Độ Chạy Nhanh Không Tương Tác (Quick CLI Smoke Test)

```powershell
# Chạy trên Windows mà không bật hộp thoại UAC (kiểm chứng Non-Admin graceful fallback)
.\target\release\healthcheck-pc.exe --no-elevate --quick --export both
```

**Kỳ vọng đầu ra:**
1. Hiển thị banner vàng thông báo đang chạy ở chế độ `NON-ADMIN (GIỚI HẠN)` mà không bị crash.
2. Hoàn tất quét phần cứng trong `< 3.5 giây`.
3. In ra Điểm tổng (`0–100`), Kết luận (`Verdict`), 5 trụ cột, danh sách Cờ đỏ / Cảnh báo vàng (nếu có), và Gợi ý thương lượng tiếng Việt.
4. Sinh 2 file tại thư mục hiện tại:
   - `healthcheck-report-YYYYMMDD-HHMMSS.html` (mở được offline trên mọi trình duyệt, in PDF đẹp)
   - `healthcheck-report-YYYYMMDD-HHMMSS.json`
5. Mã `SHA-256` in trên Terminal, trong file `.html`, và trong trường `"sha256"` của file `.json` trùng khớp 100%.

---

## 3. Chế Độ Menu Tương Tác Đầy Đủ (Interactive Mode)

```powershell
# Trên Windows: tự động bật hộp thoại UAC xin quyền Administrator
.\target\release\healthcheck-pc.exe
```

**Kịch bản nghiệm thu tương tác:**
1. **UAC Fallback Test:** Mở `.exe`, bấm **No** ở hộp thoại UAC → ứng dụng vẫn mở Menu với trạng thái `[NON-ADMIN]` rõ ràng.
2. **UAC Admin Test:** Mở lại `.exe`, bấm **Yes** → Menu hiển thị `[ADMIN]` xanh, chạy `[1] Quét Pháp Y Toàn Diện` để đọc đầy đủ Event Log 30 ngày & Storage Reliability.
3. **Stress Test (`[5]`):** Chọn `30s` → xác minh tiến độ cập nhật mỗi giây, kết thúc in `% Throttling`, `0 RAM bit errors` và độ sụt Pin (nếu là laptop).
4. **Disk Speed Test (`[6]`):** Xác nhận chạy `256MB` → in tốc độ Write/Read MB/s và xác minh **không còn file tạm** nào sót lại trong thư mục tạm.
5. **Audio Test (`[7]`):** Nghe rõ lần lượt Loa Trái → Loa Phải → dải trầm Bass Sweep `90–180Hz`.
6. **Keyboard & 4-in-1 Offline HTML Suite (`[8]`):**
   - Kiểm tra `[1]` gõ phím trực tiếp trong CMD và bấm `ESC` 2 lần thoát sạch về Menu.
   - Kiểm tra `[2]` mở trình duyệt trang HTML offline có đủ 4 tab: Màn hình 7 màu + đo Hz, Full Bàn phím + Key Chatter `< 35ms`, Webcam + Mic sóng âm/ghi phát lại, Touchpad/Chuột.
7. **Export (`[9]`):** Xuất biên bản HTML & JSON, đối chiếu chữ ký `SHA-256`.

---

## 4. Chuẩn Bị USB Portable Kèm `smartctl` (Tùy Chọn Cho MacBook Apple Silicon)

Để mở khóa thông số NVMe TBW / Giờ chạy / % hao mòn trên MacBook M1/M2/M3/M4 mà không cần `sudo`:
```text
USB_DRIVE/
├── healthcheck-pc.exe         # Binary Windows x86_64
├── healthcheck-pc-macos       # Binary macOS arm64/x86_64
└── bin/
    ├── smartctl               # Binary smartctl macOS (từ smartmontools)
    └── smartctl.exe           # (Tùy chọn) Binary smartctl Windows
```
Công cụ sẽ tự động phát hiện `smartctl` trong cùng thư mục thực thi hoặc `./bin/` mà không cần cấu hình thêm.
