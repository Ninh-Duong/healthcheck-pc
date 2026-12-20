use crate::models::{AuditReport, CheckStatus, DeviceKind, Lang, Severity, Thresholds};
use std::fmt::Write;
use std::path::{Path, PathBuf};

pub fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"), '\'' => out.push_str("&#39;"), _ => out.push(ch),
        }
    }
    out
}

fn sanitize_filename_part(input: &str) -> String {
    let cleaned: String = input.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() { "PC".into() } else { trimmed.chars().take(28).collect() }
}

/// Resolves the single centralized output folder (`--out-dir` or `<app_root>/reports/`).
pub fn resolve_output_dir(custom: Option<&Path>) -> PathBuf {
    if let Some(dir) = custom { return dir.to_path_buf(); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // When launched from `target/debug` or `target/release`, step up to repo root.
            let is_cargo_out = dir.file_name().is_some_and(|n| n == "release" || n == "debug")
                && dir.parent().and_then(Path::file_name).is_some_and(|n| n == "target");
            let root = if is_cargo_out { dir.parent().and_then(Path::parent).unwrap_or(dir) } else { dir };
            return root.join("reports");
        }
    }
    PathBuf::from("reports")
}

pub fn ensure_output_dir(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("Failed to create output directory '{}': {e}", out_dir.display()))
}

pub fn default_report_path(report: &AuditReport, ext: &str, out_dir: &Path) -> PathBuf {
    let model = sanitize_filename_part(&report.snapshot.specs.model);
    let kind = report.device_kind.slug();
    let digits: String = report.snapshot.collected_at_utc.chars().filter(|c| c.is_ascii_digit()).take(14).collect();
    let ts = if digits.len() >= 14 { format!("{}-{}", &digits[..8], &digits[8..14]) } else { digits };
    out_dir.join(format!("healthcheck-{kind}-{model}-{ts}.{ext}"))
}

pub fn export_json(report: &AuditReport, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) { ensure_output_dir(parent)?; }
    let json = serde_json::to_string_pretty(report).map_err(|e| format!("JSON serialize error: {e}"))?;
    std::fs::write(path, json).map_err(|e| format!("Failed to write JSON report: {e}"))
}

pub fn export_html(report: &AuditReport, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) { ensure_output_dir(parent)?; }
    std::fs::write(path, render_html_report(report)).map_err(|e| format!("Failed to write HTML report: {e}"))
}

pub fn write_offline_hardware_tester(kind: DeviceKind, lang: Lang, out_dir: &Path) -> Result<PathBuf, String> {
    ensure_output_dir(out_dir)?;
    let path = out_dir.join(format!("offline-hardware-suite-{}-{}.html", kind.slug(), lang.code()));
    let html = OFFLINE_TESTER_HTML.replace("__DEFAULT_LANG__", lang.code()).replace("__DEFAULT_PROFILE__", kind.slug());
    std::fs::write(&path, html).map_err(|e| format!("Failed to write Offline Tester HTML: {e}"))?;
    Ok(path)
}

fn bar_color(pct: u8) -> &'static str {
    if pct >= Thresholds::HEALTH_GOOD_MIN { "#22c55e" } else if pct >= Thresholds::HEALTH_WARN_MIN { "#f59e0b" } else { "#ef4444" }
}

fn render_component_cards(report: &AuditReport) -> String {
    let mut out = String::new();
    for c in &report.components {
        let cls = match c.status { CheckStatus::Pass => "pass", CheckStatus::Warn => "warn", CheckStatus::Fail => "fail", CheckStatus::Info => "info" };
        let mut kv = String::new();
        for (k, v) in c.metrics.iter().take(5) {
            let _ = write!(kv, "<div><span class='mk'>{}:</span> {}</div>", html_escape(k), html_escape(v));
        }
        let _ = write!(out, "<div class='comp-card'><div class='comp-head'><strong>{}</strong><span class='badge {cls}'>{}% {}</span></div>\
            <div class='bar'><div class='bar-fill' style='width:{}%;background:{}'></div></div>\
            <div class='comp-hl'>{}</div><div class='comp-kv'>{kv}</div></div>",
            html_escape(&c.name), c.health_pct, c.status.label(), c.health_pct, bar_color(c.health_pct), html_escape(&c.headline));
    }
    out
}

fn render_alerts_html(report: &AuditReport, lang: Lang) -> String {
    if report.alerts.is_empty() {
        return format!("<p class='ok-box'>{}</p>", lang.tr("No health alerts detected.", "Khong phat hien canh bao bat thuong nao."));
    }
    let mut out = String::new();
    for a in &report.alerts {
        let (cls, tag) = match a.severity {
            Severity::Critical => ("crit", lang.tr("CRITICAL", "NGHIEM TRONG")),
            Severity::Warning => ("warn-box", lang.tr("WARNING", "CANH BAO")),
        };
        let _ = write!(out, "<div class='flag {cls}'><div class='flag-title'>[{tag}] {} — {}</div><div>{}</div><div class='tip'>{}: {}</div></div>",
            html_escape(&a.category), html_escape(&a.title), html_escape(&a.detail), lang.tr("Recommendation", "Khuyen nghi"), html_escape(&a.action_tip));
    }
    out
}

fn render_gpu_rows(report: &AuditReport) -> String {
    let mut out = String::new();
    for g in &report.snapshot.specs.gpus {
        let vram = g.vram_mb.map(|m| format!("{m} MB")).unwrap_or_else(|| "-".into());
        let temp = g.temperature_c.map(|t| format!("{t}C")).unwrap_or_else(|| "-".into());
        let err = if g.error_code == 0 { "OK".into() } else { format!("CODE {}", g.error_code) };
        let _ = write!(out, "<tr><td>{}</td><td>{vram}</td><td>{}</td><td>{temp}</td><td>{}</td><td>{err}</td></tr>",
            html_escape(&g.name), html_escape(&g.driver_version), html_escape(g.pcie_info.as_deref().unwrap_or("-")));
    }
    if out.is_empty() { out.push_str("<tr><td colspan='6'>N/A</td></tr>"); }
    out
}

fn render_ram_rows(report: &AuditReport) -> String {
    let mut out = String::new();
    for r in &report.snapshot.specs.ram_sticks {
        let rated = r.speed_mhz.map(|m| format!("{m} MHz")).unwrap_or_else(|| "-".into());
        let active = r.configured_mhz.map(|m| format!("{m} MHz")).unwrap_or_else(|| "-".into());
        let _ = write!(out, "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1} GB</td><td>{}</td><td>{rated} / {active}</td></tr>",
            html_escape(&r.slot), html_escape(&r.manufacturer), html_escape(&r.part_number), r.capacity_gb, html_escape(&r.memory_type));
    }
    if out.is_empty() { out.push_str("<tr><td colspan='6'>Unified / N/A</td></tr>"); }
    out
}

fn render_disk_and_volume_sections(report: &AuditReport, lang: Lang) -> (String, String) {
    let mut disk_rows = String::new();
    for d in &report.snapshot.disks {
        let _ = write!(disk_rows, "<tr><td>{}</td><td>{} / {}</td><td>{:.0} GB</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            html_escape(&d.model), html_escape(&d.bus_type), html_escape(&d.media_type), d.size_gb, html_escape(&d.smart_status),
            d.wear_pct.map(|w| format!("{w}%")).unwrap_or_else(|| "-".into()),
            d.available_spare_pct.map(|p| format!("{p}%")).unwrap_or_else(|| "-".into()),
            d.power_on_hours.map(|h| format!("{h} h")).unwrap_or_else(|| "-".into()));
    }
    if disk_rows.is_empty() { disk_rows.push_str("<tr><td colspan='7'>N/A</td></tr>"); }

    let vol_section = if report.snapshot.volumes.is_empty() { String::new() } else {
        let mut rows = String::new();
        for v in &report.snapshot.volumes {
            let _ = write!(rows, "<tr><td>{}</td><td>{}</td><td>{}</td><td>{:.1} GB</td><td>{:.1} GB ({:.1}%)</td></tr>",
                html_escape(&v.mount), html_escape(&v.label), html_escape(&v.fs), v.total_gb, v.free_gb, v.free_pct);
        }
        format!("<section><h2>{}</h2><table><tr><th>Mount</th><th>Label</th><th>FS</th><th>Total</th><th>Free</th></tr>{rows}</table></section>", lang.tr("Storage Volumes", "Phan Vung O Cung"))
    };
    (disk_rows, vol_section)
}

fn render_benchmarks_section(report: &AuditReport, lang: Lang) -> String {
    let mut parts = String::new();
    if let Some(cb) = &report.benchmarks.cpu {
        let _ = write!(parts, "<div class='card'><strong>CPU Bench ({}s, {}T):</strong> Single {:.0} kops/s | Multi Boost {:.0} → Sustained {:.0} kops/s | Throttling: <strong>{:.1}%</strong></div>",
            cb.duration_secs, cb.threads, cb.single_core_kops, cb.multi_boost_kops, cb.multi_sustained_kops, cb.throttle_drop_pct);
    }
    if let Some(rb) = &report.benchmarks.ram {
        let _ = write!(parts, "<div class='card'><strong>RAM Bench ({} MB, {} patterns):</strong> Bit Errors: <strong>{}</strong> | Bandwidth: <strong>{:.1} GB/s</strong> | Latency: <strong>{:.1} ns</strong></div>",
            rb.tested_mb, rb.patterns_run, rb.bit_errors, rb.bandwidth_gb_s, rb.latency_ns);
    }
    if let Some(db) = &report.benchmarks.disk {
        let _ = write!(parts, "<div class='card'><strong>Disk Bench ({} MB):</strong> Seq W/R: <strong>{:.0}/{:.0} MB/s</strong> | Rand 4K R/W: <strong>{:.0}/{:.0} IOPS</strong> | Avg Lat: <strong>{:.0} us</strong></div>",
            db.file_size_mb, db.seq_write_mb_s, db.seq_read_mb_s, db.rand4k_read_iops, db.rand4k_write_iops, db.rand4k_latency_us);
    }
    if parts.is_empty() { String::new() } else { format!("<section><h2>{}</h2><div class='grid'>{parts}</div></section>", lang.tr("Active Hardware Benchmarks", "Ket Qua Benchmark Phan Cung Chu Dong")) }
}

fn render_battery_section(report: &AuditReport, lang: Lang) -> String {
    if report.device_kind != DeviceKind::Laptop { return String::new(); }
    let bat = &report.snapshot.battery;
    let u = bat.unit_label();
    let body = if bat.present {
        format!("{}: <strong>{}</strong> | Cycles: <strong>{}</strong> | Design: {} {u} | Full: {} {u} | Status: {}",
            lang.tr("Health", "Suc khoe"), bat.health_pct.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "-".into()),
            bat.cycle_count.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            bat.design_capacity_mwh.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            bat.full_charge_capacity_mwh.map(|v| v.to_string()).unwrap_or_else(|| "-".into()), html_escape(&bat.status_text))
    } else { lang.tr("No battery detected on laptop.", "Khong phat hien pin tren laptop.").into() };
    format!("<section><h2>{}</h2><p>{body}</p></section>", lang.tr("Battery & Charger", "Pin & Bo Sac"))
}

pub fn render_html_report(report: &AuditReport) -> String {
    let (lang, s, sp) = (report.lang, &report.snapshot, &report.snapshot.specs);
    let (hero_bg, hero_fg) = if report.health_pct >= Thresholds::HEALTH_GOOD_MIN { ("#0f5132", "#d1e7dd") }
        else if report.health_pct >= Thresholds::HEALTH_WARN_MIN { ("#664d03", "#fff3cd") }
        else { ("#842029", "#f8d7da") };
    let (comp_cards, alert_html) = (render_component_cards(report), render_alerts_html(report, lang));
    let (gpu_rows, ram_rows) = (render_gpu_rows(report), render_ram_rows(report));
    let (disk_rows, vol_section) = render_disk_and_volume_sections(report, lang);
    let (bench_section, battery_section) = (render_benchmarks_section(report, lang), render_battery_section(report, lang));
    let tips_li: String = if report.recommendations.is_empty() {
        format!("<li>{}</li>", lang.tr("All component diagnostics look healthy.", "Tat ca cac bo phan deu o trang thai tot."))
    } else { report.recommendations.iter().map(|t| format!("<li>{}</li>", html_escape(t))).collect() };

    format!(
        r#"<!DOCTYPE html>
<html lang="{lang_code}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{doc_title} ({profile_label}) — {model}</title>
<style>
  body{{font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;background:#0f172a;color:#e2e8f0;margin:0;padding:24px;line-height:1.5}}
  .wrap{{max-width:1040px;margin:0 auto;background:#1e293b;border-radius:14px;padding:28px;box-shadow:0 12px 32px rgba(0,0,0,.35)}}
  h1{{margin:0 0 6px;font-size:24px}} h2{{margin:24px 0 10px;font-size:17px;border-bottom:1px solid #334155;padding-bottom:6px;color:#93c5fd}}
  .meta{{color:#94a3b8;font-size:13px;margin-bottom:18px}} .score{{font-size:44px;font-weight:800}}
  .hero{{display:flex;flex-wrap:wrap;gap:16px;align-items:center;justify-content:space-between;background:{hero_bg};color:{hero_fg};padding:18px 22px;border-radius:10px}}
  .cards{{display:grid;grid-template-columns:repeat(auto-fit,minmax(290px,1fr));gap:12px}} .comp-card{{background:#0f172a;border:1px solid #334155;border-radius:10px;padding:14px}}
  .comp-head{{display:flex;justify-content:space-between;align-items:center;margin-bottom:8px}} .bar{{height:7px;background:#1e293b;border-radius:4px;overflow:hidden;margin-bottom:8px}} .bar-fill{{height:100%}}
  .comp-hl{{font-size:12px;color:#cbd5e1;margin-bottom:8px}} .comp-kv{{font-size:12px;color:#94a3b8;line-height:1.5}} .mk{{color:#e2e8f0}}
  table{{width:100%;border-collapse:collapse;margin-top:8px;font-size:13px}} th,td{{border:1px solid #334155;padding:8px 10px;text-align:left}} th{{background:#0f172a;color:#cbd5e1}}
  .badge{{padding:3px 8px;border-radius:6px;font-weight:700;font-size:11px}} .pass{{background:#14532d;color:#86efac}} .warn{{background:#713f12;color:#fde047}} .fail{{background:#7f1d1d;color:#fca5a5}} .info{{background:#1e3a8a;color:#bfdbfe}}
  .flag{{padding:12px 14px;border-radius:8px;margin-bottom:10px;font-size:13px}} .crit{{background:#450a0a;border-left:5px solid #ef4444}} .warn-box{{background:#422006;border-left:5px solid #f59e0b}} .ok-box{{background:#052e16;border-left:5px solid #22c55e;padding:12px;border-radius:8px}}
  .flag-title{{font-weight:700;margin-bottom:4px}} .tip{{color:#fde68a;margin-top:4px}} .grid{{display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:12px;font-size:13px}}
  .card{{background:#0f172a;padding:12px 14px;border-radius:8px;border:1px solid #334155}} .hash{{font-family:Consolas,monospace;font-size:12px;background:#020617;padding:10px;border-radius:8px;word-break:break-all;color:#38bdf8}}
  @media print{{body{{background:#fff;color:#111}} .wrap{{background:#fff;box-shadow:none}} th,.comp-card,.card{{background:#f8fafc;color:#111}}}}
</style></head><body><div class="wrap">
  <h1>{doc_title} — {profile_label}</h1>
  <div class="meta">UTC: {collected} | Tool v{ver} | OS: {os_name} {os_ver} ({arch}) | Privilege: {priv}</div>
  <div class="hero">
    <div><div style="font-size:13px;opacity:.9">{health_lbl} ({profile_label})</div><div style="font-size:20px;font-weight:700;margin-top:4px">{mfr} {model}</div><div style="font-size:13px;margin-top:2px">Serial: <strong>{serial}</strong></div></div>
    <div class="score">{pct}%</div>
  </div>
  <section><h2>{h_parts}</h2><div class="cards">{comp_cards}</div></section>
  {bench_section}
  <section><h2>{h_alerts}</h2>{alert_html}</section>
  <section><h2>GPU</h2><table><tr><th>GPU</th><th>VRAM</th><th>Driver</th><th>Temp</th><th>PCIe</th><th>Status</th></tr>{gpu_rows}</table></section>
  <section><h2>RAM ({ch_mode})</h2><table><tr><th>Slot</th><th>Vendor</th><th>Part Number</th><th>Size</th><th>Type</th><th>Rated / Active</th></tr>{ram_rows}</table></section>
  {battery_section}
  <section><h2>{h_disk}</h2><table><tr><th>Model</th><th>Bus / Type</th><th>Size</th><th>SMART</th><th>Wear</th><th>Spare</th><th>Hours</th></tr>{disk_rows}</table></section>
  {vol_section}
  <section><h2>{h_rec}</h2><ul>{tips_li}</ul></section>
  <section><h2>SHA-256 Fingerprint</h2><div class="hash">{sha256}</div></section>
</div></body></html>"#,
        lang_code = lang.code(), doc_title = lang.tr("PC Health Check Report", "Bao Cao Kiem Tra Suc Khoe May Tinh"),
        profile_label = report.device_kind.label(lang), model = html_escape(&sp.model), collected = html_escape(&s.collected_at_utc),
        ver = html_escape(&report.tool_version), os_name = html_escape(&sp.os_name), os_ver = html_escape(&sp.os_version),
        arch = html_escape(&sp.arch), priv = if s.is_admin { "Administrator / Root" } else { "Standard User" },
        health_lbl = lang.tr("OVERALL SYSTEM HEALTH", "SUC KHOE TONG THE HE THONG"), mfr = html_escape(&sp.manufacturer),
        serial = html_escape(&sp.serial_number), pct = report.health_pct,
        h_parts = lang.tr("Per-Component Health Cards", "The Suc Khoe Tung Bo Phan"), h_alerts = lang.tr("Health Alerts", "Canh Bao Suc Khoe"),
        ch_mode = html_escape(&sp.memory.channel_mode), h_disk = lang.tr("Storage & S.M.A.R.T", "O Cung & S.M.A.R.T"),
        h_rec = lang.tr("Maintenance & Upgrade Recommendations", "Khuyen Nghi Bao Tri & Nang Cap"), sha256 = html_escape(&report.sha256_fingerprint),
    )
}

const OFFLINE_TESTER_HTML: &str = include_str!("offline_tester.html");

#[cfg(test)]
mod tests {
    use super::{default_report_path, html_escape, render_html_report, resolve_output_dir};
    use crate::models::{ActiveBenchSuite, AuditReport, CheckStatus, ComponentId, ComponentReport, DeviceKind, GpuInfo, Lang, RawSystemSnapshot};
    use std::path::Path;

    #[test]
    fn escapes_xss_and_routes_reports_into_centralized_dir() {
        assert_eq!(html_escape("<script>alert(\"xss\")</script>'&"), "&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;&#39;&amp;");
        assert_eq!(resolve_output_dir(Some(Path::new("custom-out"))), Path::new("custom-out"));
        assert!(resolve_output_dir(None).ends_with("reports"));

        let xss = "<script>alert(\"xss\")</script>'&";
        let mut snap = RawSystemSnapshot { collected_at_utc: "2026-12-20T14:30:55Z".into(), ..Default::default() };
        snap.specs.model = xss.into();
        snap.specs.gpus.push(GpuInfo { name: "RTX 4070".into(), vram_mb: Some(12288), error_code: 0, ..Default::default() });
        let report = AuditReport {
            tool_version: "0.4.0".into(), device_kind: DeviceKind::Desktop, lang: Lang::En, snapshot: snap, health_pct: 92,
            components: vec![ComponentReport { id: ComponentId::Gpu, name: "GPU".into(), health_pct: 100, weight: 20, status: CheckStatus::Pass, headline: "RTX 4070 12GB".into(), metrics: vec![("VRAM".into(), "12288 MB".into())] }],
            alerts: vec![], recommendations: vec![], benchmarks: ActiveBenchSuite::default(), sha256_fingerprint: "abc123".into(),
        };
        let html = render_html_report(&report);
        assert!(!html.contains(xss) && html.contains("92%") && html.contains("12288 MB") && !html.contains("Battery & Charger"));
        let p = default_report_path(&report, "html", Path::new("reports"));
        assert!(p.starts_with("reports") && p.to_string_lossy().contains("healthcheck-desktop-"));
    }
}
