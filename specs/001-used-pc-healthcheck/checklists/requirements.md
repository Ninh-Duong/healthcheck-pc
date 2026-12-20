# Specification Quality Checklist: `001-used-pc-healthcheck`

**Purpose:** Kiểm định tính đầy đủ, nhất quán, không mơ hồ và sẵn sàng triển khai của tài liệu `spec.md` trước khi thiết kế kiến trúc và viết mã.  
**Created:** 2026-12-20  
**Feature:** [spec.md](spec.md)

---

## Content & Clarity Quality

- [x] Không nhồi nhét chi tiết cài đặt kỹ thuật (không buộc tên crate, thư viện hay cú pháp nội bộ) vào đặc tả nghiệp vụ `spec.md`.
- [x] Tập trung rõ vào giá trị cho người dùng cuối (người mua/bán PC & Laptop cũ, kỹ thuật viên kiểm máy nhanh tại chỗ).
- [x] Toàn bộ 8 nhóm quyết định chuyên sâu từ người dùng đã được ghi nhận rõ trong mục `## Clarifications -> ### Session 2026-12-20`.
- [x] Không còn bất kỳ dấu `[NEEDS CLARIFICATION]` nào chưa được giải quyết.

## Requirement Completeness

- [x] Bao phủ đầy đủ cả 8 nhóm tính năng: (1) Windows Auto-UAC & Non-Admin fallback, (2) Chấm điểm 0–100 + Hard Red-Flag Veto + HTML/JSON Report + Negotiation Tips + SHA-256, (3) Specs/EDID/GPU Code 43/MDM & `/etc/hosts` bypass/Autopilot/Computrace/KMS, (4) Battery & Charger Wattage + SSD Cross-check, (5) Storage S.M.A.R.T + Portable `smartctl` + Opt-in 256MB Speed Test, (6) 30-day Stability BSOD/WHEA/Panic + Fresh OS `< 7d` warning, (7) 30s/60s CPU+RAM 256MB Stress Test + Throttling & Battery Sag, (8) Peripherals/Device Manager/Wi-Fi RSSI + Stereo/Bass 90–180Hz Audio + CMD Quick Keyboard + Offline 4-in-1 HTML Suite.
- [x] Mọi Functional Requirement (`FR-001`..`FR-015`) đều có thể kiểm chứng được bằng test tự động hoặc kịch bản nghiệm thu rõ ràng.
- [x] Các Edge Cases thực tế (từ chối UAC, máy Desktop không pin, thiếu EDID, thiếu `smartctl`, lệnh OS treo, thiếu dung lượng đĩa, ký tự XSS, bấm `Ctrl+C`) đều đã được định nghĩa hành vi an toàn.
- [x] Tiêu chí thành công (`SC-001`..`SC-006`) đều đo lường được định lượng (`< 3.5s`, `< 5 MB`, 100% Veto accuracy, 0 temp file leaks, 100% NIST SHA-256 & XSS escape).

## Readiness Gate

- [x] Đặc tả nhất quán 100% với Hiến pháp dự án (`.specify/memory/constitution.md`).
- [x] Sẵn sàng chuyển sang bước kiến trúc (`research.md`, `data-model.md`, `contracts/cli-and-report.md`, `plan.md`, `tasks.md`).
