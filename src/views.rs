use crate::models::{
    AuditReport, CheckStatus, ComponentId, ComponentReport, DeviceKind, Lang, RawSystemSnapshot,
    Severity, Thresholds,
};
use crossterm::execute;
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};
use std::fmt::Display;
use std::io;

fn opt<T: Display>(v: Option<T>) -> String {
    v.map(|x| x.to_string()).unwrap_or_else(|| "N/A".into())
}

fn opt_unit<T: Display>(v: Option<T>, unit: &str) -> String {
    v.map(|x| format!("{x} {unit}")).unwrap_or_else(|| "N/A".into())
}

fn opt_bool(v: Option<bool>, lang: Lang) -> &'static str {
    match v {
        Some(true) => lang.tr("Yes", "Co"),
        Some(false) => lang.tr("No", "Khong"),
        None => lang.tr("Unknown", "Khong ro"),
    }
}

pub fn health_color(pct: u8) -> Color {
    if pct >= Thresholds::HEALTH_GOOD_MIN {
        Color::Green
    } else if pct >= Thresholds::HEALTH_WARN_MIN {
        Color::Yellow
    } else {
        Color::Red
    }
}

pub fn status_color(st: CheckStatus) -> Color {
    match st {
        CheckStatus::Pass => Color::Green,
        CheckStatus::Warn => Color::Yellow,
        CheckStatus::Fail => Color::Red,
        CheckStatus::Info => Color::Cyan,
    }
}

pub fn print_part_by_part_summary(rep: &AuditReport) {
    let (lang, sp, mut out) = (rep.lang, &rep.snapshot.specs, io::stdout());
    println!("{}: {} | {}: {} {} | Serial: {}", lang.tr("Workflow", "Che do"), rep.device_kind.label(lang), lang.tr("Device", "Thiet bi"), sp.manufacturer, sp.model, sp.serial_number);
    println!("OS: {} {} ({}) | {}: {}", sp.os_name, sp.os_version, sp.arch, lang.tr("Privilege", "Quyen"), if rep.snapshot.is_admin { "Admin / Root" } else { "Standard User" });

    println!("\n=== {} ({}) ===", lang.tr("PART-BY-PART DEVICE HEALTH SUMMARY", "TONG HOP SUC KHOE TUNG BO PHAN THIET BI"), rep.device_kind.label(lang));
    for c in &rep.components {
        let _ = execute!(out, Print("  ["), SetForegroundColor(status_color(c.status)), Print(format!("{:<4}", c.status.label())), ResetColor, Print(format!("] {:<22} ", c.name)), SetForegroundColor(health_color(c.health_pct)), Print(format!("{:>3}%", c.health_pct)), ResetColor, Print(format!("  | {}\n", c.headline)));
    }
    println!("------------------------------------------------------------------------------");
    let _ = execute!(out, Print(format!("=> {}: ", lang.tr("OVERALL SYSTEM HEALTH", "SUC KHOE TONG THE HE THONG"))), SetForegroundColor(health_color(rep.health_pct)), Print(format!("{}%\n", rep.health_pct)), ResetColor);

    print_alerts_block(rep, None);
    if !rep.snapshot.notes.is_empty() {
        println!("\n--- {} ---", lang.tr("SYSTEM NOTES", "GHI CHU HE THONG"));
        for n in &rep.snapshot.notes { println!("  - {n}"); }
    }
    println!("\nSHA-256 Fingerprint: {}", rep.sha256_fingerprint);
}

pub fn print_component_detail(rep: &AuditReport, id: ComponentId) {
    let lang = rep.lang;
    let Some(comp) = rep.components.iter().find(|c| c.id == id) else {
        println!("{}", lang.tr("This component is not active in the current workflow profile (press [P] to switch Desktop/Laptop).", "Bo phan nay khong co trong che do hien tai (bam [P] de chuyen Desktop/Laptop)."));
        return;
    };

    print_component_header(&mut io::stdout(), comp, lang);
    for (k, v) in &comp.metrics { println!("  {:<26}: {v}", k); }

    let s = &rep.snapshot;
    match id {
        ComponentId::Ram => print_ram_modules(s, lang),
        ComponentId::Gpu => print_gpu_adapters(s, lang),
        ComponentId::Storage => print_storage_details(s, lang),
        ComponentId::BoardPowerOs => print_crash_events(s, lang),
        ComponentId::NetworkDisplayIo => print_net_display_details(s, lang),
        ComponentId::Cpu | ComponentId::Battery => {}
    }
    print_alerts_block(rep, Some(id));
}

fn print_ram_modules(s: &RawSystemSnapshot, lang: Lang) {
    if s.specs.ram_sticks.is_empty() { return; }
    println!("\n--- {} ---", lang.tr("RAM MODULES / SLOTS", "CHI TIET TUNG KHE RAM"));
    for r in &s.specs.ram_sticks {
        println!("  - {}: {} {} | {:.1} GB | {} | Rated: {} / Active: {}", r.slot, r.manufacturer, r.part_number, r.capacity_gb, r.memory_type, opt_unit(r.speed_mhz, "MHz"), opt_unit(r.configured_mhz, "MHz"));
    }
}

fn print_gpu_adapters(s: &RawSystemSnapshot, lang: Lang) {
    if s.specs.gpus.is_empty() { return; }
    println!("\n--- {} ---", lang.tr("GPU ADAPTERS", "CHI TIET CARD DO HOA (GPU)"));
    for g in &s.specs.gpus {
        println!("  - {} | VRAM: {} | Driver: {} ({}) | Code: {}", g.name, opt_unit(g.vram_mb, "MB"), g.driver_version, g.driver_date.as_deref().unwrap_or("-"), g.error_code);
        if g.temperature_c.is_some() || g.power_watts.is_some() || g.pcie_info.is_some() {
            println!("    Temp: {} | Load: {} | Power: {} | PCIe: {}", opt_unit(g.temperature_c, "C"), opt_unit(g.utilization_pct, "%"), g.power_watts.map(|w| format!("{w:.1} W")).unwrap_or_else(|| "N/A".into()), g.pcie_info.as_deref().unwrap_or("N/A"));
        }
    }
}

fn print_storage_details(s: &RawSystemSnapshot, lang: Lang) {
    println!("\n--- {} ---", lang.tr("PHYSICAL DRIVES", "O CUNG VAT LY"));
    for d in &s.disks {
        println!("  - {} ({} / {}) — {:.0} GB [{}]", d.model, d.bus_type, d.media_type, d.size_gb, d.source);
        println!("    SMART: {} | Wear: {} | Spare: {} | Temp: {} | Hours: {} | TBW: {}", d.smart_status, opt_unit(d.wear_pct, "%"), opt_unit(d.available_spare_pct, "%"), opt_unit(d.temperature_c, "C"), opt_unit(d.power_on_hours, "h"), d.tbw_tb.map(|t| format!("{t:.1} TB")).unwrap_or_else(|| "N/A".into()));
    }
    if !s.volumes.is_empty() {
        println!("\n--- {} ---", lang.tr("VOLUMES / FREE SPACE", "PHAN VUNG & DUNG LUONG TRONG"));
        for v in &s.volumes {
            println!("  - {} ({}, {}) — Free: {:.1} / {:.1} GB ({:.1}%)", v.mount, v.label, v.fs, v.free_gb, v.total_gb, v.free_pct);
        }
    }
}

fn print_crash_events(s: &RawSystemSnapshot, lang: Lang) {
    if s.stability.recent_crash_summaries.is_empty() { return; }
    println!("\n--- {} ---", lang.tr("RECENT CRASH EVENTS (30D)", "SU CO GAN DAY (30 NGAY)"));
    for c in &s.stability.recent_crash_summaries { println!("  * {c}"); }
}

fn print_net_display_details(s: &RawSystemSnapshot, lang: Lang) {
    println!("\n--- {} ---", lang.tr("DISPLAYS (EDID)", "MAN HINH (EDID)"));
    for d in &s.specs.displays {
        println!("  - {} | ID: {}/{} | {}: {} | {} @ {}", d.name, d.manufacturer_code, d.product_code, lang.tr("Year", "Nam SX"), opt(d.manufacture_year), d.resolution, opt_unit(d.refresh_rate_hz, "Hz"));
    }
    if !s.peripherals.problem_devices.is_empty() {
        println!("\n--- {} ---", lang.tr("DEVICE MANAGER ERRORS", "THIET BI LOI (!)"));
        for pd in &s.peripherals.problem_devices { println!("  [!] {} (Class: {}, Code {})", pd.name, pd.device_class, pd.error_code); }
    }
    println!("  Bluetooth: {} | USB: {} | Cameras: {} | Audio: {}", opt_bool(s.peripherals.bluetooth_present, lang), s.peripherals.usb_device_count, s.peripherals.camera_names.len(), s.peripherals.audio_devices.len());
}

fn print_component_header(out: &mut io::Stdout, comp: &ComponentReport, lang: Lang) {
    println!("==============================================================================");
    let _ = execute!(out, Print(format!("  {} — {}: ", comp.name.to_uppercase(), lang.tr("HEALTH", "SUC KHOE"))), SetForegroundColor(health_color(comp.health_pct)), Print(format!("{}% [{}]\n", comp.health_pct, comp.status.label())), ResetColor);
    println!("  {}", comp.headline);
    println!("==============================================================================");
}

fn print_alerts_block(rep: &AuditReport, filter: Option<ComponentId>) {
    let (lang, mut out) = (rep.lang, io::stdout());
    let list: Vec<_> = rep.alerts.iter().filter(|a| filter.is_none_or(|id| a.component == id)).collect();
    println!("\n--- {} ({}) ---", lang.tr("HEALTH ALERTS", "CANH BAO SUC KHOE"), list.len());
    if list.is_empty() {
        let _ = execute!(out, SetForegroundColor(Color::Green), Print(format!("  {}\n", lang.tr("No issues detected.", "Khong phat hien van de bat thuong."))), ResetColor);
        return;
    }
    for a in list {
        let (ac, tag) = match a.severity { Severity::Critical => (Color::Red, "CRITICAL"), Severity::Warning => (Color::Yellow, "WARNING ") };
        let _ = execute!(out, SetForegroundColor(ac), Print(format!("  [{tag}] {}: {}\n", a.category, a.title)), ResetColor);
        println!("     {}: {}", lang.tr("Detail", "Chi tiet"), a.detail);
        println!("     {}: {}", lang.tr("Recommendation", "Khuyen nghi"), a.action_tip);
    }
}

pub fn print_laptop_battery_stress_note(rep: &AuditReport) {
    if rep.device_kind != DeviceKind::Laptop { return; }
    if let Some(c) = &rep.benchmarks.cpu {
        println!("  {}: {} -> {} | {}: {} -> {}", rep.lang.tr("Battery during CPU test", "Pin trong luc test CPU"), opt_unit(c.battery_before_pct, "%"), opt_unit(c.battery_after_pct, "%"), rep.lang.tr("Voltage", "Dien ap"), opt_unit(c.voltage_before_mv, "mV"), opt_unit(c.voltage_after_mv, "mV"));
    }
}
