# Feature Specification: `healthcheck-pc` — Công Cụ Pháp Y & Kiểm Định PC/Laptop Cũ (Windows & macOS)

**Feature Branch:** `001-used-pc-healthcheck`  
**Created:** 2026-12-20  
**Status:** Approved & Clarified  
**Target Users:** Người mua/bán PC & Laptop cũ, kỹ thuật viên kiểm tra máy nhanh tại chỗ (chạy trực tiếp từ USB hoặc thư mục cục bộ, không cần cài đặt, không cần Internet).

---

## 1. Problem Statement & Value Proposition

Khi đi mua bán PC hoặc Laptop đã qua sử dụng, người dùng thường chỉ kiểm tra sơ sài bằng mắt thường (xem cấu hình cơ bản, mở vài ứng dụng), dẫn đến rủi ro cao gặp phải:
- Máy bị khóa doanh nghiệp ẩn (MDM, Autopilot/Intune, Computrace, Find My) hoặc máy Mac đã bị chặn `/etc/hosts` để qua mặt MDM (sẽ khóa lại khi cài mới OS).
- Máy bị lỗi phần cứng ngầm: GPU chết mã Code 43, ổ SSD sắp hỏng hoặc bị tráo ổ mới (< 50 giờ chạy) để che giấu tuổi máy, pin đã bị thay lô hoặc reset mạch (chu kỳ sạc cực thấp nhưng SSD đã chạy hàng nghìn giờ), màn hình đã bị thay tấm nền kém chất lượng, IC sạc lỗi khiến công suất nạp yếu.
- Lịch sử lỗi sập nguồn (Kernel-Power 41), màn hình xanh (BSOD/WHEA) hoặc Kernel Panic bị che giấu bằng cách cài lại hệ điều hành ngay trước khi bán.
- Máy bị quá nhiệt/bóp xung mạnh (thermal/power throttling), lỗi RAM khi chạy nóng, tụt pin ảo dưới tải, loa rè dải trầm, phím kẹt/nhảy đúp (key chatter), điểm chết màn hình, webcam/mic/touchpad hỏng.

`healthcheck-pc` giải quyết bài toán này bằng một **công cụ dòng lệnh tương tác (Interactive Terminal Menu) portable 1 file duy nhất**, quét pháp y sâu trong vài giây, chấm điểm minh bạch `0–100` kèm **Luật Điểm Liệt (Hard Red-Flag Veto)**, cung cấp **Gợi ý thương lượng giá**, bài **Stress Test thực chiến**, **Bộ test ngoại vi & HTML 4-trong-1 offline**, và xuất **Biên bản HTML/JSON có chữ ký kiểm chứng SHA-256**.

---

## 2. Clarifications

### Session 2026-12-20

Toàn bộ 8 quyết định chuyên sâu đã được người dùng xác nhận và khóa vào đặc tả:

1. **Quyền Administrator trên Windows:** Tự động bật hộp thoại xin quyền **Administrator (UAC)** ngay khi khởi chạy trên Windows; nếu người dùng bấm từ chối UAC hoặc chạy với cờ không nâng quyền (`--no-elevate`), ứng dụng hạ cấp an toàn sang chế độ Non-Admin kèm banner cảnh báo rõ ràng thay vì thoát lỗi.
2. **Chấm điểm, Điểm Liệt & Biên bản:** Áp dụng hệ thống chấm điểm trọng số `0–100` kết hợp **Luật Điểm Liệt (Hard Red-Flag Veto)** ép kết luận về `Critical / KHÔNG NÊN MUA` khi dính lỗi chí mạng, kèm **Gợi ý thương lượng giá** tiếng Việt và xuất biên bản **HTML tự chứa / JSON** có **mã băm kiểm chứng `SHA-256`**.
3. **Pháp y Cấu hình, Màn hình & Chống khóa/Lừa đảo:** Thu thập đầy đủ CPU, từng khe RAM, GPU kèm phát hiện lỗi **Code 43**, giải mã **EDID màn hình** (mã hãng, mã panel, năm sản xuất, tần số quét Hz); kiểm tra **MDM + phát hiện chặn `/etc/hosts` bypass + Find My + SIP/FileVault** trên macOS; kiểm tra **Autopilot/Intune + Computrace + kích hoạt KMS lậu 180 ngày + TPM/Secure Boot/BitLocker** trên Windows.
4. **Pháp y Pin, Cổng sạc & Đối chiếu chéo:** Đọc dung lượng thiết kế, dung lượng thực tế (mWh/mAh), độ chai %, số chu kỳ sạc (Cycle Count), điện áp (mV), **công suất sạc tức thời (Watts)** để phát hiện lỗi IC sạc/củ sạc yếu, và **đối chiếu chéo chu kỳ pin với tổng giờ chạy SSD** để phát hiện pin thay mới hoặc reset mạch.
5. **Pháp y Ổ cứng, S.M.A.R.T & Benchmark tùy chọn:** Đọc sức khỏe & S.M.A.R.T gốc trên Windows; tự động dò tìm công cụ `smartctl` đi kèm (trên USB/thư mục chạy hoặc hệ thống) để mở khóa thông số NVMe (TBW, giờ chạy, phần trăm hao mòn, lỗi media) trên macOS Apple Silicon không cần `sudo` và bổ sung cho Windows; cảnh báo ổ mới thay `< 50 giờ`; hỗ trợ **Test tốc độ Đọc/Ghi tuần tự nhanh 256MB theo yêu cầu (opt-in)** với cam kết tự động xóa sạch file tạm kể cả khi thoát đột ngột.
6. **Lịch sử Lỗi ngầm (30 ngày) & Phát hiện xóa dấu vết:** Quét lịch sử sự cố 30 ngày gần nhất (`Kernel-Power 41`, `BugCheck 1001`/Minidump, `WHEA-Logger 17/18/19` trên Windows; `DiagnosticReports/*.panic|*.ips` trên macOS) kết hợp **Cảnh báo vàng nếu hệ điều hành mới được cài lại dưới 7 ngày**.
7. **Stress Test Thực Chiến (30s / 60s):** Cho phép người dùng chọn thời lượng `30s` hoặc `60s` — ép tải 100% các luồng CPU kết hợp kiểm tra lỗi bit trên vùng nhớ RAM `256MB`, đo **% tụt hiệu năng (Thermal/Power Throttling)** và đo **độ sụt % / mV của Pin** dưới tải nặng.
8. **Ngoại vi & Bộ Test Tương Tác:** Quét thiết bị lỗi chấm than trong Device Manager và cường độ sóng Wi-Fi RSSI; phát bài test **Loa Trái → Loa Phải → Bass Sweep 90–180Hz** để phát hiện loa rè; bài **Test phím nhanh ngay trong Terminal**; và sinh **Trang HTML Offline 4-trong-1** (Màn hình 7 màu + đo Hz thực tế, Bàn phím đầy đủ + phát hiện Key Chatter `< 35ms`, Webcam live + độ phân giải, Mic sóng âm + ghi phát lại, Touchpad/Chuột).

---

## 3. User Scenarios & Testing

### User Story 1 — Khởi Chạy An Toàn, Quét Pháp Y Nhanh & Chấm Điểm Minh Bạch (Priority: P1)
Là người đi mua laptop cũ, tôi cắm USB chạy `healthcheck-pc` trực tiếp trên máy người bán để trong vài giây nắm được toàn bộ tình trạng thật của máy (cấu hình, khóa doanh nghiệp, pin, ổ cứng, lịch sử lỗi) kèm điểm số `0–100`, danh sách cờ đỏ chí mạng và gợi ý thương lượng giá.

**Acceptance Scenarios:**
1. **Given** người dùng mở công cụ trên Windows chưa có quyền Admin và không truyền `--no-elevate`, **When** ứng dụng khởi động, **Then** hộp thoại UAC hiện lên xin quyền; nếu đồng ý, ứng dụng chạy ở phiên Admin đầy đủ; nếu từ chối, ứng dụng vẫn mở được Menu ở chế độ Non-Admin kèm banner cảnh báo rõ mục nào bị giới hạn.
2. **Given** người dùng chọn quét toàn bộ (Full Forensic Scan) hoặc chạy `--quick`, **When** quá trình thu thập kết thúc, **Then** màn hình hiển thị tóm tắt 5 trụ cột, điểm số `0–100`, kết luận (`RẤT TỐT` / `KHÁ` / `CẦN THƯƠNG LƯỢNG` / `KHÔNG NÊN MUA`), các cờ đỏ/cảnh báo vàng và gợi ý thương lượng tiếng Việt.
3. **Given** một máy đạt điểm trung bình `92/100` nhưng dính ít nhất 1 Hard Red Flag (ví dụ: GPU Code 43 hoặc macOS bị chặn `/etc/hosts` bypass MDM), **When** hệ thống tính kết luận, **Then** Luật Điểm Liệt (Hard Red-Flag Veto) bắt buộc ép kết luận về `KHÔNG NÊN MUA (Critical)` và nêu rõ lý do cờ đỏ ở vị trí nổi bật nhất.
4. **Given** máy là PC để bàn (Desktop không có Pin), **When** hệ thống chấm điểm, **Then** mục Pin hiển thị trạng thái `N/A (Desktop)` và trọng số được chuẩn hóa lại trên các trụ cột hiện có để máy tốt vẫn có thể đạt tới `100/100`.

### User Story 2 — Pháp Y Chống Lừa Đảo Phần Cứng, Khóa Doanh Nghiệp & Đối Chiếu Chéo (Priority: P1)
Là người kiểm định máy cũ, tôi cần công cụ bóc tách các dấu hiệu gian lận phổ biến như khóa MDM ẩn, kích hoạt KMS lậu, thay màn hình lô, thay pin/reset mạch pin, hoặc tráo SSD mới để che số giờ sử dụng thực tế.

**Acceptance Scenarios:**
1. **Given** máy macOS có các dòng chặn domain MDM Apple trong `/etc/hosts`, **When** chạy quét bảo mật, **Then** hệ thống phát hiện chính xác các domain bị chặn và gắn Hard Red Flag `MDM Bypass via /etc/hosts`.
2. **Given** máy Windows đang kích hoạt bằng KMS 180 ngày (Volume KMS) hoặc có dấu hiệu Autopilot/Intune/Computrace, **When** chạy quét bảo mật & bản quyền, **Then** hệ thống phân biệt rõ OEM/Retail với KMS 180 ngày (cảnh báo bản quyền) và gắn Hard Red Flag cho Autopilot/Intune/Computrace.
3. **Given** máy có ổ SSD đã chạy `>= 1500 giờ` nhưng Pin báo `<= 20 chu kỳ sạc`, **When** chạy đối chiếu chéo, **Then** hệ thống phát sinh cảnh báo nghi vấn pin đã bị thay mới (pin linh kiện/bên thứ 3) hoặc đã bị reset mạch BMS.
4. **Given** máy có ổ cứng báo tổng giờ chạy `< 50 giờ` hoặc hệ điều hành mới cài đặt `< 7 ngày`, **When** quét ổ cứng & lịch sử ổn định, **Then** hệ thống phát sinh cảnh báo vàng tương ứng để người mua lưu ý nguy cơ tráo ổ hoặc mới xóa sạch lịch sử lỗi BSOD/Panic.
5. **Given** màn hình cung cấp dữ liệu EDID, **When** giải mã EDID, **Then** hiển thị mã hãng (3 ký tự), mã panel, năm sản xuất và tần số quét (Hz) để đối chiếu với đời máy.

### User Story 3 — Pháp Y Ổ Cứng S.M.A.R.T, Hỗ Trợ Portable `smartctl` & Disk Speed Test An Toàn (Priority: P2)
Là người mua máy (đặc biệt là MacBook Apple Silicon hoặc laptop NVMe), tôi muốn đọc chi tiết TBW, độ hao mòn %, số giờ chạy, nhiệt độ ổ cứng và có thể bấm kiểm tra tốc độ Đọc/Ghi thực tế mà không để lại rác trên máy người bán.

**Acceptance Scenarios:**
1. **Given** trên USB hoặc hệ thống có đặt sẵn công cụ `smartctl` portable, **When** chạy trên macOS Apple Silicon (không cần `sudo`) hoặc Windows, **Then** công cụ tự động phát hiện `smartctl`, đọc các chỉ số NVMe S.M.A.R.T (TBW, % hao mòn, giờ chạy, nhiệt độ, lỗi media) và gộp vào báo cáo.
2. **Given** máy không có `smartctl`, **When** chạy quét ổ cứng, **Then** công cụ vẫn thu thập được thông tin ổ cứng cơ bản từ API gốc của OS và ghi chú rõ cần đặt `smartctl` đi kèm nếu muốn xem sâu hơn trên Apple Silicon.
3. **Given** người dùng chủ động chọn bài **Quick Disk Speed Test (256MB)**, **When** bài test hoàn tất hoặc bị lỗi/ngắt giữa chừng, **Then** tốc độ Ghi tuần tự (MB/s) và Đọc tuần tự (MB/s) được hiển thị, và tệp tạm 256MB bị xóa sạch hoàn toàn khỏi ổ đĩa.

### User Story 4 — Stress Test Thực Chiến 30s / 60s (CPU + RAM 256MB + Throttling + Sụt Pin) (Priority: P2)
Là người mua laptop cũ, tôi muốn ép tải thực tế trong 30 hoặc 60 giây để kiểm tra máy có bị sập nguồn, lỗi bit RAM khi nóng, tản nhiệt kém (bóp xung mạnh) hay tụt pin/sụt áp bất thường không.

**Acceptance Scenarios:**
1. **Given** người dùng chọn mục Stress Test trong Menu, **When** chọn thời lượng `30s` hoặc `60s`, **Then** hệ thống ép tải 100% luồng CPU và thực hiện ghi/đọc kiểm chứng mẫu bit trên vùng nhớ `256MB` RAM liên tục, đồng thời cập nhật tiến trình mỗi giây.
2. **Given** bài Stress Test hoàn tất, **When** tính toán kết quả, **Then** hiển thị thông lượng đầu/cuối, `% tụt hiệu năng (Throttling)`, số lỗi bit RAM (`0` là đạt; `> 0` kích hoạt Hard Red Flag), và mức sụt `% Pin` / `mV điện áp` trước–sau tải.

### User Story 5 — Kiểm Tra Ngoại Vi, Loa Trái/Phải/Bass Rè, Phím CMD & Suite HTML 4-trong-1 Offline (Priority: P2)
Là người đi xem máy, tôi muốn kiểm tra nhanh các lỗi phần cứng ngoại vi (chấm than driver, sóng Wi-Fi yếu, loa rè bass, phím kẹt/chatter, điểm chết màn hình, webcam, mic, touchpad) hoàn toàn offline.

**Acceptance Scenarios:**
1. **Given** máy có thiết bị lỗi trong Device Manager hoặc sóng Wi-Fi yếu, **When** quét ngoại vi, **Then** hệ thống liệt kê danh sách thiết bị có mã lỗi khác `0` và hiển thị cường độ tín hiệu Wi-Fi (RSSI / %).
2. **Given** người dùng chọn bài **Test Loa**, **When** chạy kiểm tra, **Then** công cụ lần lượt phát tín hiệu sang Loa Trái, Loa Phải và quét âm trầm Bass Sweep `90–180Hz` giúp tai người nghe phát hiện ngay tình trạng mất kênh hoặc màng loa rè.
3. **Given** người dùng chọn bài **Test Phím Nhanh trong Terminal**, **When** gõ từng phím, **Then** phím nhấn và dấu thời gian được hiển thị trực tiếp, cảnh báo nếu lặp phím `< 35ms`, và nhấn `ESC` 2 lần liên tiếp để thoát sạch về Menu.
4. **Given** người dùng chọn mở **Trang HTML Tester 4-trong-1 Offline**, **When** mở trình duyệt mặc định, **Then** trang hoạt động 100% không cần Internet với 4 tab tương tác: (1) Màn hình 7 màu Fullscreen + đo Hz thực tế, (2) Bàn phím đầy đủ phân biệt phím Trái/Phải + bắt Key Chatter `< 35ms`, (3) Webcam live + độ phân giải & Micro sóng âm + ghi âm phát lại, (4) Touchpad/Chuột.

### User Story 6 — Xuất Biên Bản HTML/JSON Tự Chứa Kèm Mã Băm Kiểm Chứng SHA-256 (Priority: P1)
Là người mua hoặc chủ shop bán máy uy tín, tôi cần xuất biên bản kiểm định đẹp, in/lưu PDF được, không dính lỗi bảo mật hiển thị, và có mã kiểm chứng `SHA-256` chống chỉnh sửa kết quả.

**Acceptance Scenarios:**
1. **Given** đã có kết quả quét (từ Menu hoặc cờ `--quick --export html|json`), **When** xuất biên bản HTML hoặc JSON, **Then** tệp được tạo ngay tại thư mục làm việc với tên chứa timestamp, chứa đầy đủ điểm số, kết luận, cờ đỏ, gợi ý thương lượng, bảng thông số pháp y và mã `SHA-256`.
2. **Given** dữ liệu hệ thống chứa các ký tự HTML đặc biệt (ví dụ `<script>`, `"`, `&` trong tên thiết bị hoặc SSID Wi-Fi), **When** xuất biên bản HTML, **Then** 100% dữ liệu động được mã hóa thoát ký tự an toàn (XSS-safe), không thể thực thi mã độc trên trình duyệt.

---

## 4. Functional Requirements

- **FR-001 (Interactive Menu & CLI Mode):** Hỗ trợ giao diện Menu tương tác trong Terminal điều hướng bằng phím số `[0–9]` và phím mũi tên `↑/↓ + Enter`, đồng thời hỗ trợ chế độ chạy nhanh không tương tác qua tham số dòng lệnh (`--quick`, `--export html|json`, `--no-elevate`, `--help`).
- **FR-002 (Windows Auto-UAC & Safe Fallback):** Trên Windows, tự động kiểm tra quyền Administrator khi khởi động và kích hoạt hộp thoại UAC nếu chưa có quyền (trừ khi truyền `--no-elevate`). Nếu người dùng từ chối UAC, tự động hạ cấp sang chế độ Non-Admin với banner cảnh báo rõ ràng mà không gây lỗi dừng chương trình.
- **FR-003 (Hardware Specs, GPU Code 43 & EDID Forensics):** Thu thập thông tin hệ thống (hãng, model, serial, BIOS, ngày cài OS), CPU, danh sách từng khe RAM (dung lượng, tốc độ, hãng, vị trí khe), GPU (tên, VRAM, driver, trạng thái lỗi đặc biệt Code 43), và giải mã dữ liệu EDID màn hình (hãng tấm nền, mã sản phẩm, năm sản xuất, tần số quét Hz).
- **FR-004 (Anti-Fraud & Enterprise Lock Forensics):**
  - *Windows:* Phát hiện Autopilot/Intune/MDM/AzureAD enrollment, Computrace/Absolute (`rpcnet*`), trạng thái TPM, Secure Boot, BitLocker, và kênh kích hoạt bản quyền Windows (OEM/Retail so với KMS 180 ngày).
  - *macOS:* Phát hiện MDM/DEP enrollment, kiểm tra `/etc/hosts` để phát hiện hành vi chặn domain MDM của Apple, phát hiện Find My Mac / Activation Lock, SIP và FileVault.
- **FR-005 (Battery, Charger Wattage & Cross-Check Forensics):** Thu thập dung lượng thiết kế, dung lượng tối đa hiện tại, phần trăm sức khỏe/chai pin, số chu kỳ sạc, điện áp (mV), công suất sạc/xả tức thời (Watts) và công suất củ sạc (nếu có). Thực hiện đối chiếu chéo giữa số chu kỳ pin với tổng giờ chạy SSD để cảnh báo pin thay mới/reset mạch, và đối chiếu năm sản xuất màn hình EDID với thông tin máy.
- **FR-006 (Storage S.M.A.R.T & Portable `smartctl` Auto-Discovery):** Đọc thông số ổ đĩa và S.M.A.R.T từ hệ điều hành, đồng thời tự động phát hiện công cụ `smartctl` portable (cùng thư mục thực thi, thư mục `./bin/`, hoặc PATH hệ thống) để đọc sâu chỉ số NVMe/SATA (TBW, % hao mòn, giờ chạy, nhiệt độ, lỗi media) mà không yêu cầu `sudo` trên Apple Silicon. Cảnh báo nếu ổ cứng mới chạy `< 50 giờ`.
- **FR-007 (Opt-in 256MB Sequential Disk Speed Test):** Cung cấp bài kiểm tra tốc độ Ghi tuần tự (có ép xả đệm đĩa) và Đọc tuần tự 256MB chỉ chạy khi người dùng xác nhận; tệp tạm 256MB bắt buộc phải được tự động dọn sạch trong mọi kịch bản kết thúc.
- **FR-008 (30-Day Hidden Crash & Fresh OS Wipe Forensics):** Quét lịch sử sự cố 30 ngày gần nhất (Windows: `Kernel-Power 41`, `BugCheck 1001`, đếm tệp Minidump, `WHEA-Logger 17/18/19`; macOS: `DiagnosticReports/*.panic` và `*.ips` `bug_type: 210`). Phát sinh cảnh báo vàng nếu tuổi cài đặt hệ điều hành `< 7 ngày`.
- **FR-009 (Practical Stress Test 30s / 60s):** Cho phép chọn thời lượng `30s` hoặc `60s`; ép tải 100% luồng CPU kết hợp ghi/đọc kiểm chứng lỗi bit trên vùng nhớ RAM `256MB`; báo cáo tiến độ từng giây; tính `% tụt hiệu năng (Throttling)` giữa 5 giây đầu và 5 giây cuối cùng độ sụt `% Pin` / `mV` trước–sau tải.
- **FR-010 (Peripheral Health & Wi-Fi RSSI):** Quét danh sách thiết bị lỗi trong Device Manager (`ConfigManagerErrorCode != 0` trên Windows) và hiện diện ngoại vi cơ bản (Camera, Audio, Bluetooth), đo chất lượng tín hiệu Wi-Fi (RSSI / %).
- **FR-011 (Stereo Audio & Bass Sweep Speaker Test):** Phát chuỗi âm thanh kiểm thử Loa Trái → Loa Phải → dải trầm Bass Sweep `90–180Hz` hoàn toàn offline nhằm phát hiện mất kênh hoặc loa rè.
- **FR-012 (Quick Terminal Keyboard Test):** Cho phép kiểm tra phím trực tiếp trong cửa sổ Terminal, cảnh báo hiện tượng lặp phím bất thường (Key Chatter `< 35ms`), và thoát an toàn bằng nhấn `ESC` 2 lần liên tiếp.
- **FR-013 (Offline 4-in-1 Interactive HTML Suite):** Sinh và mở trang kiểm định phần cứng HTML hoạt động 100% offline gồm: (1) Màn hình 7 màu Fullscreen + ước lượng tần số quét Hz, (2) Bàn phím đầy đủ phân biệt phím Trái/Phải + bắt Key Chatter `< 35ms`, (3) Webcam live kèm độ phân giải + Micro hiển thị sóng âm và ghi âm phát lại, (4) Touchpad/Chuột (phím trái/giữa/phải, cuộn, rê).
- **FR-014 (Weighted 0–100 Scoring, Hard Red-Flag Veto & Negotiation Tips):** Tính điểm 5 trụ cột tổng 100 (tự điều chỉnh trọng số cho máy Desktop không có Pin), áp dụng Luật Điểm Liệt (Hard Red-Flag Veto) khi phát hiện cờ đỏ chí mạng, và sinh danh sách gợi ý thương lượng giá cụ thể theo từng lỗi phát hiện được.
- **FR-015 (Tamper-Evident HTML & JSON Reporting):** Xuất biên bản JSON có cấu trúc và biên bản HTML tự chứa đẹp mắt (hỗ trợ in/lưu PDF, 100% chống XSS), đính kèm mã băm kiểm chứng `SHA-256` tính từ dữ liệu báo cáo chuẩn hóa.

---

## 5. Edge Cases & Fault Tolerance

1. **Từ chối quyền Admin trên Windows:** Hệ thống vẫn chạy bình thường, không hiển thị báo lỗi đỏ giả cho Event Log hoặc Storage Reliability nếu chỉ thiếu quyền; đánh dấu rõ trạng thái `Skipped (Requires Admin)`.
2. **Máy Desktop không có Pin / UPS:** Mục Pin hiển thị `Desktop / Không có Pin`, không bị trừ điểm, trọng số 15% của Pin được phân bổ đều tỷ lệ cho 4 trụ cột còn lại.
3. **Màn hình ngoài hoặc VM không có EDID:** Không lỗi, ghi nhận `EDID Unavailable` và bỏ qua bước đối chiếu năm sản xuất màn hình.
4. **Thiếu `smartctl` trên macOS Apple Silicon:** Không lỗi, hiển thị thông tin ổ đĩa cơ bản từ hệ thống và kèm hướng dẫn đặt `smartctl` portable cùng thư mục USB để xem đủ TBW/giờ chạy.
5. **Lệnh hệ điều hành bị treo (WMI/CIM hỏng hoặc thiết bị phản hồi chậm):** Mọi lệnh OS đều có giới hạn thời gian cứng; hết giờ tự hủy tiến trình con, đánh dấu hạng mục đó bị timeout và tiếp tục hoàn tất các hạng mục còn lại.
6. **Không đủ dung lượng trống (< 512MB) khi chạy Disk Speed Test 256MB:** Kiểm tra/xử lý lỗi ghi an toàn, dọn sạch tệp tạm ngay lập tức và thông báo rõ cho người dùng.
7. **Tên thiết bị, BIOS hoặc SSID Wi-Fi chứa ký tự đặc biệt / mã HTML:** Tự động thoát ký tự an toàn trước khi đưa vào biên bản HTML.
8. **Người dùng bấm `Ctrl+C` giữa bài Disk Speed Test hoặc Terminal Keyboard Test:** Trạng thái raw mode của Terminal được khôi phục sạch sẽ và tệp tạm 256MB được xóa tự động.

---

## 6. Measurable Success Criteria

- **SC-001 (Scan Speed):** Thời gian chạy quét pháp y đầy đủ (không tính Stress Test và Disk Speed Test) hoàn thành trong **< 3.5 giây** trên máy Windows/macOS phổ thông.
- **SC-002 (Zero-Install Portability):** Ứng dụng chạy từ **1 file thực thi duy nhất** (kích thước release mục tiêu `< 5 MB`), hoạt động 100% offline không cần cài runtime bên ngoài.
- **SC-003 (Veto Accuracy):** 100% kịch bản kiểm thử chứa Hard Red Flag (dù các mục khác hoàn hảo 90–95 điểm) đều cho ra kết luận `Critical / KHÔNG NÊN MUA`.
- **SC-004 (Forensic Detection Coverage):** 100% các mẫu kiểm thử giả lập (EDID decode, GPU Code 43, KMS vs OEM, `/etc/hosts` MDM bypass, `ioreg` battery, `smartctl` NVMe JSON, SSD-vs-Battery cross-check, Fresh OS `< 7 ngày`) được phát hiện chính xác trong bộ kiểm thử tự động.
- **SC-005 (Read-Only & Cleanup Guarantee):** Sau khi chạy toàn bộ các bài kiểm tra (bao gồm cả Disk Speed Test 256MB), **0 tệp benchmark tạm** còn sót lại trên đĩa và **0 thay đổi cấu hình hệ thống** xảy ra.
- **SC-006 (Integrity & Security):** Mã `SHA-256` khớp 100% với bộ vector chuẩn NIST và mọi payload chứa ký tự XSS đều bị vô hiệu hóa hoàn toàn trong biên bản HTML xuất ra.
