use crate::models::{
    ActiveBenchSuite, AuditReport, CheckStatus, ComponentId, ComponentReport, CpuBenchResult,
    DeviceKind, DiskBenchResult, HealthAlert, Lang, ProfileMode, RamBenchResult, RawSystemSnapshot,
    Severity, Thresholds,
};
use crate::sha256::sha256_hex;

struct Comp<'a> {
    id: ComponentId, name: &'a str, weight: u8, lang: Lang, health: u8, status: CheckStatus,
    metrics: Vec<(String, String)>, alerts: &'a mut Vec<HealthAlert>,
}

impl<'a> Comp<'a> {
    fn new(id: ComponentId, weight: u8, lang: Lang, alerts: &'a mut Vec<HealthAlert>) -> Self {
        Self { id, name: id.label(lang), weight, lang, health: 100, status: CheckStatus::Pass, metrics: Vec::new(), alerts }
    }
    fn m(&mut self, en: &str, vi: &str, val: impl Into<String>) { self.metrics.push((self.lang.tr(en, vi).into(), val.into())); }
    fn add(&mut self, d: u8, st: CheckStatus, sev: Severity, t: (&str, &str), det: (&str, &str), tip: (&str, &str)) {
        self.health = self.health.saturating_sub(d);
        self.status = match (self.status, st) {
            (CheckStatus::Fail, _) | (_, CheckStatus::Fail) => CheckStatus::Fail,
            (CheckStatus::Warn, _) | (_, CheckStatus::Warn) => CheckStatus::Warn,
            _ => self.status,
        };
        let l = self.lang;
        self.alerts.push(HealthAlert { severity: sev, component: self.id, category: self.name.into(), title: l.tr(t.0, t.1).into(), detail: l.tr(det.0, det.1).into(), action_tip: l.tr(tip.0, tip.1).into() });
    }
    fn warn(&mut self, d: u8, t: (&str, &str), det: (&str, &str), tip: (&str, &str)) { self.add(d, CheckStatus::Warn, Severity::Warning, t, det, tip); }
    fn fail(&mut self, d: u8, t: (&str, &str), det: (&str, &str), tip: (&str, &str)) { self.add(d, CheckStatus::Fail, Severity::Warning, t, det, tip); }
    fn crit(&mut self, d: u8, t: (&str, &str), det: (&str, &str), tip: (&str, &str)) { self.add(d, CheckStatus::Fail, Severity::Critical, t, det, tip); }
    fn finish(self, headline: impl Into<String>) -> ComponentReport {
        ComponentReport { id: self.id, name: self.name.into(), health_pct: self.health, weight: self.weight, status: self.status, headline: headline.into(), metrics: self.metrics }
    }
}

fn or_na(s: &str) -> &str { let t = s.trim(); if t.is_empty() { "N/A" } else { t } }
fn opt<T: std::fmt::Display>(v: Option<T>, sfx: &str) -> String { v.map(|x| format!("{x}{sfx}")).unwrap_or_else(|| "N/A".into()) }

fn score_cpu(snap: &RawSystemSnapshot, weight: u8, lang: Lang, bench: Option<&CpuBenchResult>, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let (sp, st) = (&snap.specs, &snap.stability);
    let mut c = Comp::new(ComponentId::Cpu, weight, lang, alerts);
    if st.whea_hardware_error_count > 0 {
        let n = st.whea_hardware_error_count;
        c.crit(60, (&format!("CPU/Cache/PCIe WHEA hardware error ({n})"), &format!("Loi phan cung WHEA CPU/Cache/PCIe ({n})")), ("Low-level hardware errors logged by WHEA.", "He thong ghi nhan loi phan cung tang thap trong WHEA."), ("Reset CPU overclock/undervolt, verify RAM XMP/EXPO, check PCIe seating, and update BIOS.", "Tat ep xung/undervolt CPU, kiem tra RAM XMP/EXPO, khe PCIe va cap nhat BIOS."));
    }
    if let Some(t) = sp.cpu_temp_c {
        if t >= 90 { c.fail(25, (&format!("CPU overheating ({t}C >= 90C)"), &format!("CPU qua nhiet ({t}C >= 90C)")), ("CPU package temperature reached critical levels.", "Nhiet do CPU cham nguong qua nhiet."), ("Clean cooler fans/heatsink, check mount pressure, and reapply thermal paste.", "Ve sinh quat/tan nhiet, kiem tra luc ep heatsink va thay keo tan nhiet.")); }
        else if t >= 80 { c.warn(10, (&format!("CPU running warm ({t}C >= 80C)"), &format!("CPU hoi nong ({t}C >= 80C)")), ("CPU package temperature is elevated.", "Nhiet do CPU dang o muc cao."), ("Check fan profile, clean dust filters, and improve airflow.", "Kiem tra che do quat, ve sinh luoi bui va cai thien luong gio.")); }
    }
    if let Some(b) = bench {
        if b.throttle_drop_pct > Thresholds::THROTTLE_CRIT_PCT { c.fail(25, (&format!("Heavy CPU throttling ({:.1}% > 25%)", b.throttle_drop_pct), &format!("CPU giam xung nang ({:.1}% > 25%)", b.throttle_drop_pct)), ("Sustained multi-core throughput dropped over 25%.", "Hieu nang da nhan duy tri giam hon 25%."), ("Clean cooler heatsink/fans and reapply thermal paste.", "Ve sinh quat/tan nhiet va thay keo tan nhiet cho CPU.")); }
        else if b.throttle_drop_pct > Thresholds::THROTTLE_WARN_PCT { c.warn(12, (&format!("Moderate CPU throttling ({:.1}% > 15%)", b.throttle_drop_pct), &format!("CPU giam xung trung binh ({:.1}% > 15%)", b.throttle_drop_pct)), ("Sustained multi-core throughput dipped under all-core load.", "Hieu nang da nhan giam nhe khi chay full tai."), ("Check fan profile and clear dust from cooling vents.", "Kiem tra che do quat va ve sinh khe thong gio.")); }
    }
    let (base, load, temp) = (sp.cpu_base_mhz.map(|m| format!(" @ {m} MHz")).unwrap_or_default(), opt(sp.cpu_load_pct, "%"), opt(sp.cpu_temp_c, "C"));
    c.m("Model", "Model", or_na(&sp.cpu_model));
    c.m("Cores / Threads", "Nhan / Luong", format!("{}C / {}T{base}", sp.cpu_cores, sp.cpu_threads));
    c.m("L2 / L3 Cache", "Bo nho dem L2 / L3", format!("{} / {}", opt(sp.cpu_l2_kb, " KB"), opt(sp.cpu_l3_kb, " KB")));
    c.m("Load / Temp", "Tai / Nhiet do", format!("{load} | {temp}"));
    if let Some(b) = bench {
        c.m("Single / Multi", "Don nhan / Da nhan", format!("{:.0} / {:.0} kops (sust {:.0})", b.single_core_kops, b.multi_boost_kops, b.multi_sustained_kops));
        c.m("Throttle", "Giam xung", format!("{:.1}%", b.throttle_drop_pct));
    }
    let hl = match bench {
        Some(b) => format!("{} ({}C/{}T) | Throttle {:.1}%", or_na(&sp.cpu_model), sp.cpu_cores, sp.cpu_threads, b.throttle_drop_pct),
        None => format!("{} ({}C/{}T) | {load}, {temp}", or_na(&sp.cpu_model), sp.cpu_cores, sp.cpu_threads),
    };
    c.finish(hl)
}

fn score_ram(snap: &RawSystemSnapshot, kind: DeviceKind, weight: u8, lang: Lang, bench: Option<&RamBenchResult>, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let (sp, mem) = (&snap.specs, &snap.specs.memory);
    let mut c = Comp::new(ComponentId::Ram, weight, lang, alerts);
    if let Some(b) = bench.filter(|b| b.bit_errors > 0) { c.crit(70, (&format!("RAM bit integrity failure ({} errors)", b.bit_errors), &format!("Loi toan ven bit RAM ({} loi)", b.bit_errors)), ("4-pattern memory test detected corrupted bit readbacks.", "Kiem tra bo nho 4 mau phat hien sai lech du lieu bit."), ("Disable XMP/EXPO to retest, reseat RAM sticks, or replace the faulty DIMM.", "Tat XMP/EXPO test lai, cam lai thanh RAM hoac thay thanh RAM loi.")); }
    if mem.used_pct.is_some_and(|p| p >= Thresholds::RAM_USED_WARN_PCT) || mem.swap_used_mb.is_some_and(|s| s >= 4096) {
        let (u, sw) = (mem.used_pct.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "N/A".into()), mem.swap_used_mb.unwrap_or(0));
        c.warn(12, ("High memory pressure / swap usage", "Ap luc RAM cao / dung nhieu bo nho ao (Swap)"), (&format!("RAM usage is {u}, swap used is {sw} MB."), &format!("Muc dung RAM {u}, bo nho ao Swap {sw} MB.")), ("Close memory-heavy background apps or consider upgrading RAM capacity.", "Dong ung dung nen ton RAM hoac can nhac nang cap them dung luong RAM."));
    }
    if sp.ram_sticks.len() == 1 && sp.ram_slots_total.unwrap_or(0) >= 2 { c.warn(if kind == DeviceKind::Desktop { 8 } else { 5 }, ("Single-channel RAM on multi-slot board", "RAM chay Single-Channel tren main nhieu khe"), ("Only 1 memory stick is populated across multiple available slots.", "Chi lap 1 thanh RAM trong khi bo mach co tu 2 khe tro len."), ("Add a matched RAM stick to enable Dual-Channel memory bandwidth.", "Lap them 1 thanh RAM cung thong so de kich hoat bang thong Dual-Channel.")); }
    if let Some((r, cf)) = sp.ram_sticks.iter().find_map(|s| match (s.speed_mhz, s.configured_mhz) { (Some(r), Some(cf)) if cf < r && r - cf >= 400 => Some((r, cf)), _ => None }) { c.warn(6, (&format!("RAM below rated speed ({cf} vs {r} MHz)"), &format!("RAM chay thap hon xung danh dinh ({cf} vs {r} MHz)")), ("Configured RAM clock is >= 400 MHz below rated speed.", "Xung RAM hien tai thap hon xung danh dinh tu 400 MHz tro len."), ("Enable XMP/DOCP/EXPO profile in BIOS to run RAM at rated speed.", "Bat profile XMP/DOCP/EXPO trong BIOS de RAM chay dung xung danh dinh.")); }
    let used = mem.used_pct.map(|p| format!("{p:.0}%")).unwrap_or_else(|| "N/A".into());
    let slots = sp.ram_slots_total.map(|t| format!("{}/{t}", sp.ram_sticks.len())).unwrap_or_else(|| sp.ram_sticks.len().to_string());
    let speeds: Vec<String> = sp.ram_sticks.iter().filter_map(|s| s.speed_mhz.map(|r| match s.configured_mhz { Some(cf) => format!("{cf}/{r} MHz"), None => format!("{r} MHz") })).collect();
    c.m("Total RAM", "Tong RAM", format!("{:.1} GB", sp.total_ram_gb));
    c.m("Channel Mode", "Che do kenh", or_na(&mem.channel_mode));
    c.m("Slots", "Khe cam", slots);
    c.m("Used / Swap", "Da dung / Swap", format!("{used} | Swap {}", opt(mem.swap_used_mb, " MB")));
    c.m("Rated vs Configured", "Xung danh dinh / Thuc te", if speeds.is_empty() { "N/A".into() } else { speeds.join(", ") });
    if let Some(b) = bench { c.m("4-Pattern Bench", "Bench 4-Pattern", format!("Err: {} | {:.1} GB/s | {:.1} ns", b.bit_errors, b.bandwidth_gb_s, b.latency_ns)); }
    c.finish(format!("{:.1} GB | {} | {used}", sp.total_ram_gb, or_na(&mem.channel_mode)))
}

fn score_gpu(snap: &RawSystemSnapshot, weight: u8, lang: Lang, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let sp = &snap.specs;
    let mut c = Comp::new(ComponentId::Gpu, weight, lang, alerts);
    for g in &sp.gpus {
        if g.error_code != 0 { c.crit(70, (&format!("GPU Code {} hardware/driver fault ({})", g.error_code, g.name), &format!("Loi phan cung/driver GPU Code {} ({})", g.error_code, g.name)), (&format!("Graphics adapter '{}' reported error code {}.", g.name, g.error_code), &format!("Card do hoa '{}' bao ma loi {}.", g.name, g.error_code)), ("Clean-reinstall GPU drivers with DDU and inspect PCIe seating and power cables.", "Cai sach lai driver GPU (DDU) va kiem tra khe PCIe/day nguon card.")); }
        if let Some(t) = g.temperature_c {
            if t >= Thresholds::GPU_TEMP_CRIT_C { c.fail(25, (&format!("GPU overheating ({t}C >= 90C, {})", g.name), &format!("GPU qua nhiet ({t}C >= 90C, {})", g.name)), ("GPU temperature reached critical thermal levels.", "Nhiet do GPU cham nguong qua nhiet nguy hiem."), ("Check GPU fans, clean heatsink dust, and repaste GPU cooler.", "Kiem tra quat GPU, ve sinh bui tan nhiet va thay keo tan nhiet GPU.")); }
            else if t >= Thresholds::GPU_TEMP_WARN_C { c.warn(10, (&format!("GPU running warm ({t}C >= 80C, {})", g.name), &format!("GPU hoi nong ({t}C >= 80C, {})", g.name)), ("GPU temperature is elevated.", "Nhiet do GPU dang o muc cao."), ("Improve case airflow and inspect GPU fan curve.", "Cai thien luong gio thung may va kiem tra toc do quat GPU.")); }
        }
    }
    let tdr = sp.gpu_tdr_reset_count_30d;
    if tdr >= Thresholds::GPU_TDR_CRIT_COUNT { c.crit(55, (&format!("Frequent Display TDR 4101 resets ({tdr} in 30d)"), &format!("Reset driver man hinh TDR 4101 lien tuc ({tdr} lan/30 ngay)")), ("Repeated display driver timeout/recovery events indicate GPU instability.", "Driver do hoa bi treo va khoi dong lai nhieu lan trong 30 ngay."), ("Perform clean DDU driver reinstall, disable GPU overclock, and check PSU cables.", "Dung DDU cai sach driver, tat ep xung GPU va kiem tra nguon cap.")); }
    else if tdr >= Thresholds::GPU_TDR_WARN_COUNT { c.warn(15, (&format!("Recent Display TDR 4101 reset ({tdr} in 30d)"), &format!("Co su kien reset Display TDR 4101 ({tdr} lan/30 ngay)")), ("Display driver timeout/reset logged in the last 30 days.", "He thong ghi nhan su kien reset driver man hinh trong 30 ngay qua."), ("Update graphics driver to the latest stable release and monitor temperatures.", "Cap nhat driver do hoa ban on dinh moi nhat va theo doi nhiet do.")); }
    let names = if sp.gpus.is_empty() { "N/A".into() } else { sp.gpus.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(" + ") };
    let vram: Vec<String> = sp.gpus.iter().filter_map(|g| g.vram_mb.map(|v| format!("{v} MB"))).collect();
    c.m("GPU(s)", "Card do hoa", &names);
    c.m("True VRAM", "VRAM thuc", if vram.is_empty() { "N/A".into() } else { vram.join(" / ") });
    let primary = sp.gpus.iter().max_by_key(|g| (g.temperature_c.is_some(), g.vram_mb.unwrap_or(0)));
    if let Some(g) = primary {
        let drv = match &g.driver_date { Some(d) if !d.is_empty() => format!("{} ({d})", or_na(&g.driver_version)), _ => or_na(&g.driver_version).into() };
        c.m("Driver", "Driver", drv);
        let mut tel = Vec::new();
        if let Some(t) = g.temperature_c { tel.push(format!("{t}C")); }
        if let Some(w) = g.power_watts { tel.push(format!("{w:.0}W")); }
        if let Some(p) = &g.pcie_info { tel.push(p.clone()); }
        if !tel.is_empty() { c.m("Temp / Power / PCIe", "Nhiet / Dien / PCIe", tel.join(" | ")); }
    }
    c.m("TDR Resets (30d)", "Reset TDR (30 ngay)", tdr.to_string());
    let hl_name = primary.map(|g| g.name.as_str()).unwrap_or(&names);
    let hl_vram = primary.and_then(|g| g.vram_mb).map(|v| format!(" ({v} MB)")).unwrap_or_default();
    c.finish(format!("{hl_name}{hl_vram} | TDR: {tdr}"))
}

fn eval_disk_smart(d: &crate::models::StorageDisk, c: &mut Comp<'_>) {
    let st = d.smart_status.to_ascii_uppercase();
    let errs = d.media_errors.unwrap_or(0) + d.read_errors.unwrap_or(0) + d.write_errors.unwrap_or(0);
    if st.contains("FAIL") || st.contains("UNHEALTHY") || errs > 0 { c.crit(70, (&format!("Drive S.M.A.R.T / Media error ({})", d.model), &format!("Loi S.M.A.R.T / Media o cung ({})", d.model)), (&format!("Status '{}', media/read/write errors = {errs}.", d.smart_status), &format!("Trang thai '{}', tong loi media/doc/ghi = {errs}.", d.smart_status)), ("Back up critical files immediately and replace or RMA the drive.", "Sao luu du lieu quan trong ngay lap tuc va thay the/bao hanh o cung.")); }
    if let Some(w) = d.wear_pct {
        if w >= Thresholds::SSD_WEAR_CRIT { c.crit(60, (&format!("Critical SSD wear ({w}% >= 80%, {})", d.model), &format!("SSD hao mon nghiem trong ({w}% >= 80%, {})", d.model)), ("SSD is nearing its rated NAND endurance limit.", "O SSD sap cham gioi han tuoi tho ghi NAND."), ("Maintain frequent backups and plan SSD replacement soon.", "Sao luu thuong xuyen va len ke hoach thay o SSD som.")); }
        else if w >= Thresholds::SSD_WEAR_WARN { c.warn(20, (&format!("Elevated SSD wear ({w}% >= 50%, {})", d.model), &format!("SSD hao mon cao ({w}% >= 50%, {})", d.model)), ("Drive has used over half of its rated endurance.", "O cung da dung qua mot nua tuoi tho ghi."), ("Keep >= 15% free space so wear-leveling and TRIM stay efficient.", "Giu trong >= 15% dung luong de TRIM va can bang hao mon hoat dong tot.")); }
    }
    if let Some(sp) = d.available_spare_pct.filter(|&s| s <= Thresholds::SSD_SPARE_WARN) { c.fail(25, (&format!("Low SSD available spare ({sp}% <= 20%, {})", d.model), &format!("Block du phong SSD thap ({sp}% <= 20%, {})", d.model)), ("Remaining spare NAND blocks are critically low.", "Luong block du phong con lai tren SSD dang thap."), ("Back up important data and monitor drive health closely.", "Sao luu du lieu quan trong va theo doi sat suc khoe o cung.")); }
    if let Some(t) = d.temperature_c {
        if t >= Thresholds::SSD_TEMP_CRIT_C { c.fail(20, (&format!("Drive overheating ({t}C >= 70C, {})", d.model), &format!("O cung qua nhiet ({t}C >= 70C, {})", d.model)), ("Drive temperature is at unsafe thermal levels.", "Nhiet do o cung dang o muc nguy hiem."), ("Install an M.2 heatsink/thermal pad and improve airflow.", "Gan them tan nhiet/thermal pad cho M.2 va tang luong gio.")); }
        else if t >= Thresholds::SSD_TEMP_WARN_C { c.warn(10, (&format!("Warm drive temperature ({t}C >= 55C, {})", d.model), &format!("O cung hoi nong ({t}C >= 55C, {})", d.model)), ("Drive is operating warmer than ideal.", "O cung hoat dong hoi nong."), ("Clean dust filters and check airflow around storage bays.", "Ve sinh luoi bui va kiem tra luong gio khu vuc o cung.")); }
    }
    if let Some(h) = d.power_on_hours.filter(|&h| h > Thresholds::SSD_HOURS_HIGH) { c.warn(8, (&format!("High drive power-on hours ({h}h, {})", d.model), &format!("So gio chay o cung cao ({h}h, {})", d.model)), ("Drive has exceeded 10,000 power-on hours.", "O cung da vuot moc 10,000 gio hoat dong."), ("Check S.M.A.R.T counters periodically and keep backups current.", "Theo doi chi so S.M.A.R.T dinh ky va duy tri sao luu.")); }
}

fn eval_volumes_and_trim(snap: &RawSystemSnapshot, c: &mut Comp<'_>) {
    for v in &snap.volumes {
        if v.free_pct < Thresholds::DISK_FREE_CRIT_PCT { c.fail(20, (&format!("Critically low free space on {} ({:.1}% < 8%)", v.mount, v.free_pct), &format!("Dung luong trong rat thap tren {} ({:.1}% < 8%)", v.mount, v.free_pct)), ("Critically low free space slows SSD writes and increases wear.", "O cung qua day lam giam toc do SSD va tang hao mon."), ("Free up disk space to keep at least 15% free on SSD volumes.", "Don dep du lieu de giu trong it nhat 15% tren phan vung SSD.")); }
        else if v.free_pct < Thresholds::DISK_FREE_WARN_PCT { c.warn(10, (&format!("Low free space on {} ({:.1}% < 15%)", v.mount, v.free_pct), &format!("Dung luong trong thap tren {} ({:.1}% < 15%)", v.mount, v.free_pct)), ("Low free space reduces SSD SLC cache efficiency.", "Dung luong trong thap lam giam hieu qua bo dem SLC cua SSD."), ("Clean temporary files or move large archives to another drive.", "Xoa file tam hoac chuyen du lieu lon sang o luu tru khac.")); }
    }
    if snap.trim_enabled == Some(false) { c.warn(8, ("TRIM disabled on SSD", "Tinh nang TRIM dang bi tat"), ("OS TRIM/discard is disabled, accelerating SSD write amplification.", "TRIM dang tat lam giam hieu nang ghi va tang hao mon SSD."), ("Enable TRIM (`fsutil behavior set DisableDeleteNotify 0` on Windows).", "Bat TRIM (`fsutil behavior set DisableDeleteNotify 0` tren Windows).")); }
}

fn score_storage(snap: &RawSystemSnapshot, weight: u8, lang: Lang, bench: Option<&DiskBenchResult>, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let mut c = Comp::new(ComponentId::Storage, weight, lang, alerts);
    if snap.disks.is_empty() { c.warn(30, ("Storage S.M.A.R.T telemetry unavailable", "Khong doc duoc thong so S.M.A.R.T o cung"), ("No physical disk telemetry was returned by the OS.", "He thong khong tra ve du lieu suc khoe o cung vat ly."), ("Re-run as Administrator or install smartctl for full S.M.A.R.T health data.", "Chay voi quyen Administrator hoac cai dat smartctl de doc day du S.M.A.R.T.")); }
    for d in &snap.disks { eval_disk_smart(d, &mut c); }
    eval_volumes_and_trim(snap, &mut c);
    let disk_sum = if snap.disks.is_empty() { "N/A".into() } else { snap.disks.iter().map(|d| format!("{} ({:.0}GB)", d.model, d.size_gb)).collect::<Vec<_>>().join(", ") };
    c.m("Disks", "O cung", &disk_sum);
    if let Some(d) = snap.disks.first() {
        let tbw = d.tbw_tb.map(|t| format!("{t:.1}TB")).unwrap_or_else(|| "N/A".into());
        c.m("SMART / Wear / Spare", "SMART / Hao mon / Du phong", format!("{} | Wear {} | Spare {} | {} | {tbw}", or_na(&d.smart_status), opt(d.wear_pct, "%"), opt(d.available_spare_pct, "%"), opt(d.power_on_hours, "h")));
    }
    let vols: Vec<String> = snap.volumes.iter().map(|v| format!("{} {:.1}% ({:.0}/{:.0}GB)", v.mount, v.free_pct, v.free_gb, v.total_gb)).collect();
    c.m("Volume Free", "Dung luong trong", if vols.is_empty() { "N/A".into() } else { vols.join(" | ") });
    c.m("TRIM", "TRIM", match snap.trim_enabled { Some(true) => "Enabled", Some(false) => "Disabled", None => "N/A" });
    if let Some(b) = bench {
        c.m("Seq R / W", "Doc / Ghi tuan tu", format!("{:.0} / {:.0} MB/s", b.seq_read_mb_s, b.seq_write_mb_s));
        c.m("Rand 4K", "Ngau nhien 4K", format!("R {:.0} / W {:.0} IOPS ({:.0} us)", b.rand4k_read_iops, b.rand4k_write_iops, b.rand4k_latency_us));
    }
    let hl = match bench {
        Some(b) => format!("{} {} | Seq {:.0}/{:.0} MB/s", snap.disks.len(), lang.tr("drive(s)", "o cung"), b.seq_read_mb_s, b.seq_write_mb_s),
        None => format!("{} {} | {disk_sum}", snap.disks.len(), lang.tr("drive(s)", "o cung")),
    };
    c.finish(hl)
}

fn score_battery(snap: &RawSystemSnapshot, weight: u8, lang: Lang, cpu_bench: Option<&CpuBenchResult>, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let b = &snap.battery;
    let mut c = Comp::new(ComponentId::Battery, weight, lang, alerts);
    if !b.present {
        c.warn(40, ("No battery detected on laptop", "Khong phat hien pin tren laptop"), ("Laptop profile is active, but no battery telemetry was reported.", "Dang o che do Laptop nhung he thong khong thay pin."), ("Check battery connector, ACPI battery driver, or physical battery presence.", "Kiem tra cap ket noi pin, driver ACPI hoac tinh trang pin vat ly."));
        c.m("Status", "Trang thai", lang.tr("Not detected", "Khong phat hien"));
        return c.finish(lang.tr("No battery detected", "Khong phat hien pin"));
    }
    if let Some(h) = b.health_pct {
        if h < Thresholds::BATTERY_HEALTH_CRIT { c.fail(45, (&format!("Severe battery wear ({h:.1}% < 65%)"), &format!("Pin chai nang ({h:.1}% < 65%)")), ("Full-charge capacity is under 65% of design capacity.", "Dung luong sac day con duoi 65% so voi thiet ke."), ("Schedule battery replacement if unplugged runtime is too short.", "Can nhac thay pin moi neu thoi luong dung pin qua ngan.")); }
        else if h < Thresholds::BATTERY_HEALTH_WARN { c.warn(18, (&format!("Moderate battery wear ({h:.1}% < 80%)"), &format!("Pin hao mon trung binh ({h:.1}% < 80%)")), ("Full-charge capacity has degraded below 80%.", "Dung luong pin da giam xuong duoi 80%."), ("Avoid deep 0% discharges and enable an 80% charge limit if supported.", "Tranh xa can 0% va bat gioi han sac 80% neu may ho tro.")); }
    }
    if let Some(cyc) = b.cycle_count {
        if cyc > Thresholds::BATTERY_CYCLE_CRIT { c.fail(20, (&format!("Very high battery cycle count ({cyc} > 800)"), &format!("So chu ky sac rat cao ({cyc} > 800)")), ("Battery cells have exceeded typical cycle lifespan.", "Pin da vuot nguong chu ky sac thong thuong."), ("Monitor unplugged stability under load and plan battery service.", "Theo doi do on dinh khi dung pin va len ke hoach thay pin khi can.")); }
        else if cyc > Thresholds::BATTERY_CYCLE_WARN { c.warn(10, (&format!("Elevated battery cycle count ({cyc} > 500)"), &format!("So chu ky sac cao ({cyc} > 500)")), ("Battery has accumulated over 500 charge cycles.", "Pin da trai qua hon 500 chu ky sac."), ("Enable battery conservation / 80% charge cap when mostly on AC.", "Bat che do bao ve pin (gioi han 80%) khi cam sac thuong xuyen.")); }
    }
    if b.is_charging == Some(true) {
        if let Some(w) = b.adapter_watts.filter(|&w| w > 0 && w < Thresholds::ADAPTER_MIN_WATTS) { c.warn(15, (&format!("Low charger wattage ({w}W < 25W)"), &format!("Cong suat cu sac thap ({w}W < 25W)")), ("Connected charger supplies less than 25W.", "Cu sac dang cap cong suat duoi 25W."), ("Use a properly rated USB-C PD or OEM charger and inspect the cable.", "Dung cu sac OEM hoac USB-C PD du cong suat va kiem tra cap sac.")); }
    }
    if let (Some(cyc), Some(h)) = (b.cycle_count, b.health_pct) {
        if cyc > Thresholds::BATTERY_CYCLE_WARN && h >= Thresholds::BATTERY_RESET_HEALTH_PCT { c.warn(10, ("Unusual battery reading (high cycles with ~100% health)", "Chi so pin bat thuong (chu ky cao nhung health ~100%)"), (&format!("{cyc} cycles with {h:.1}% reported health."), &format!("{cyc} chu ky nhung suc khoe pin bao {h:.1}%.")), ("Run a full charge/discharge calibration to refresh battery gauge.", "Thuc hien sac day - xa de hieu chinh lai mach do pin (BMS).")); }
        let max_h = snap.disks.iter().filter_map(|d| d.power_on_hours).max().unwrap_or(0);
        if max_h >= Thresholds::SSD_CROSSCHECK_OLD_HOURS && cyc <= Thresholds::BATTERY_CROSSCHECK_LOW_CYCLES && h > Thresholds::BATTERY_SWAP_HEALTH_PCT { c.warn(10, ("Battery cycle count much newer than drive hours", "Chu ky pin moi hon nhieu so voi gio chay o cung"), (&format!("Drive has {max_h}h vs {cyc} battery cycles ({h:.1}%)."), &format!("O cung chay {max_h}h trong khi pin co {cyc} chu ky ({h:.1}%).")), ("Normal after a battery replacement or mostly-AC use; calibrate if % drifts.", "Binh thuong neu pin vua thay hoac luon cam sac; hieu chinh neu % pin nhay bat thuong.")); }
    }
    if let Some(cb) = cpu_bench.filter(|cb| cb.unplugged) {
        if let (Some(bef), Some(aft)) = (cb.battery_before_pct, cb.battery_after_pct) {
            let drop = bef.saturating_sub(aft);
            if drop >= Thresholds::BATTERY_STRESS_DROP_WARN { c.fail(20, (&format!("Rapid battery drain under load (-{drop}%)"), &format!("Pin tut nhanh khi tai nang (-{drop}%)")), (&format!("Battery dropped {drop}% ({bef}% -> {aft}%) during {}s CPU test.", cb.duration_secs), &format!("Pin giam {drop}% ({bef}% -> {aft}%) trong {}s test CPU.", cb.duration_secs)), ("High internal resistance; plug into AC for heavy workloads and check battery wear.", "Noi tro pin cao; cam sac khi chay tac vu nang va kiem tra tinh trang pin.")); }
        }
    }
    let hs = b.health_pct.map(|h| format!("{h:.1}%")).unwrap_or_else(|| "N/A".into());
    let cap = match (b.full_charge_capacity_mwh, b.design_capacity_mwh) { (Some(f), Some(d)) => format!("{f} / {d} {}", b.unit_label()), _ => "N/A".into() };
    let cyc = opt(b.cycle_count, "");
    let st = match b.charge_pct { Some(p) => format!("{p}% ({})", or_na(&b.status_text)), None => or_na(&b.status_text).into() };
    let pw = b.power_watts.map(|w| format!("{w:.1}W")).unwrap_or_else(|| "N/A".into());
    c.m("Health", "Suc khoe", &hs);
    c.m("Capacity", "Dung luong", cap);
    c.m("Cycles", "Chu ky sac", &cyc);
    c.m("Status", "Trang thai", st);
    c.m("Volt / Power / Adapter", "Dien ap / Cong suat / Sac", format!("{} | {pw} | {}", opt(b.voltage_mv, " mV"), opt(b.adapter_watts, "W")));
    c.finish(format!("{}: {hs} | {}: {cyc}", lang.tr("Health", "Suc khoe"), lang.tr("Cycles", "Chu ky")))
}

fn score_board_power_os(snap: &RawSystemSnapshot, kind: DeviceKind, weight: u8, lang: Lang, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let (sp, st, sec) = (&snap.specs, &snap.stability, &snap.security);
    let mut c = Comp::new(ComponentId::BoardPowerOs, weight, lang, alerts);
    let crashes = st.bugcheck_bsod_count.saturating_add(st.mac_panic_count);
    if crashes >= Thresholds::CRASH_COUNT_CRIT || st.kernel_power_41_count >= Thresholds::CRASH_COUNT_CRIT {
        let tip = match kind {
            DeviceKind::Desktop => ("Inspect PSU stability, RAM XMP profile, GPU drivers, and minidump files.", "Kiem tra nguon PSU, RAM XMP, driver GPU va phan tich file Minidump."),
            DeviceKind::Laptop => ("Check thermal shutdowns, standby drivers, battery stability, and crash logs.", "Kiem tra tat may qua nhiet, driver sleep/standby, pin va log crash."),
        };
        c.crit(60, (&format!("Frequent crashes / power loss (Crash: {crashes}, KP41: {})", st.kernel_power_41_count), &format!("Crash / mat nguon lap lai (Crash: {crashes}, KP41: {})", st.kernel_power_41_count)), ("3+ BSOD/Kernel Panics or unexpected power cuts in the last 30 days.", "Ghi nhan >= 3 lan BSOD/Kernel Panic hoac tat nguon dot ngot trong 30 ngay."), tip);
    } else if crashes >= Thresholds::CRASH_COUNT_WARN || st.kernel_power_41_count >= Thresholds::CRASH_COUNT_WARN {
        c.warn(18, (&format!("Recent crash / unexpected shutdown (Crash: {crashes}, KP41: {})", st.kernel_power_41_count), &format!("Co su kien crash / tat nguon dot ngot (Crash: {crashes}, KP41: {})", st.kernel_power_41_count)), ("1-2 crash or unexpected power events logged in the last 30 days.", "Co 1-2 su kien crash hoac mat nguon dot ngot trong 30 ngay qua."), ("Keep chipset/BIOS/graphics drivers updated and monitor stability.", "Cap nhat driver chipset/BIOS/do hoa va theo doi do on dinh."));
    }
    if let Some(d) = st.os_install_age_days.filter(|&d| d < Thresholds::OS_FRESH_INSTALL_DAYS) { c.warn(8, ("Recent OS installation (< 7 days)", "He dieu hanh moi cai dat (< 7 ngay)"), (&format!("OS installed {d} day(s) ago; event log history is short."), &format!("OS moi cai {d} ngay; lich su su kien he thong con ngan.")), ("Run Deep Check benchmarks to actively validate thermal and memory stability.", "Chay Deep Check (CPU/RAM/Disk) de kiem tra chu dong do on dinh.")); }
    if !sec.hosts_mdm_bypass_domains.is_empty() {
        let j = sec.hosts_mdm_bypass_domains.join(", ");
        c.crit(55, ("MDM domains blocked in /etc/hosts", "Phat hien chan domain MDM trong /etc/hosts"), (&format!("Blocked entries: {j}"), &format!("Domain bi chan: {j}")), ("Inspect /etc/hosts and verify official device management configuration.", "Kiem tra file /etc/hosts va cau hinh quan ly thiet bi chinh thuc."));
    }
    if sec.mdm_enrolled == Some(true) || sec.autopilot_or_domain_joined == Some(true) { c.warn(10, ("Organization MDM / Domain management active", "Thiet bi dang thuoc quan ly MDM / Domain"), (&format!("Details: {}", or_na(&sec.mdm_details)), &format!("Chi tiet: {}", or_na(&sec.mdm_details))), ("Normal on corporate/school devices; review Work/School accounts if personal.", "Binh thuong voi may cong ty/truong hoc; kiem tra tai khoan Work/School neu may ca nhan.")); }
    if sec.computrace_active == Some(true) { c.warn(10, ("Computrace / Absolute persistence active", "Dich vu BIOS Computrace / Absolute dang chay"), ("BIOS-level Absolute persistence agent (`rpcnet`) detected.", "Phat hien dich vu quan ly tang BIOS (`rpcnet`)."), ("Review BIOS Security settings if asset tracking is not intentionally enabled.", "Kiem tra muc Security trong BIOS neu khong chu dong su dung.")); }
    if sec.kms_crack_suspected { c.warn(10, ("Non-OEM KMS volume activation detected", "Kich hoat Windows kenh KMS (khong phai OEM/Retail)"), (&format!("License: {}", or_na(&sec.license_status)), &format!("Ban quyen: {}", or_na(&sec.license_status))), ("Verify organization KMS server or activate with a genuine Retail/OEM license.", "Xac minh may chu KMS cua to chuc hoac dung ban quyen chinh thuc.")); }
    c.m("Board / BIOS", "Main / BIOS", format!("{} {} | BIOS {}", or_na(&sp.manufacturer), or_na(&sp.model), or_na(&sp.bios_version)));
    c.m("OS & Age", "He dieu hanh & Tuoi", format!("{} {} ({})", or_na(&sp.os_name), sp.os_version.trim(), opt(st.os_install_age_days, "d")));
    c.m("KP41 / BSOD / Panic", "KP41 / BSOD / Panic", format!("{} / {} / {}", st.kernel_power_41_count, st.bugcheck_bsod_count, st.mac_panic_count));
    c.m("Security / License", "Bao mat / Ban quyen", format!("TPM/SIP: {} | Enc: {} | {}", or_na(&sec.tpm_or_sip), or_na(&sec.bitlocker_or_filevault), or_na(&sec.license_status)));
    c.finish(format!("{} | KP41: {}, Crash: {crashes}", or_na(&sp.os_name), st.kernel_power_41_count))
}

fn score_network_display_io(snap: &RawSystemSnapshot, kind: DeviceKind, weight: u8, lang: Lang, alerts: &mut Vec<HealthAlert>) -> ComponentReport {
    let (sp, pe) = (&snap.specs, &snap.peripherals);
    let mut c = Comp::new(ComponentId::NetworkDisplayIo, weight, lang, alerts);
    if !pe.problem_devices.is_empty() {
        let cnt = pe.problem_devices.len();
        let list = pe.problem_devices.iter().take(5).map(|d| format!("{} (Code {})", d.name, d.error_code)).collect::<Vec<_>>().join(", ");
        c.warn((cnt.min(3) as u8) * 12, (&format!("{cnt} device error(s) in Device Manager"), &format!("{cnt} thiet bi bao loi trong Device Manager")), (&list, &list), ("Install missing vendor drivers or inspect faulty USB/PCIe devices.", "Cai dat driver con thieu tu nha san xuat hoac kiem tra thiet bi loi."));
    }
    if kind == DeviceKind::Laptop {
        if let (Some(by), Some(d)) = (sp.bios_year, sp.displays.first()) {
            if let Some(py) = d.manufacture_year.filter(|&y| y.abs_diff(by) >= Thresholds::EDID_BIOS_YEAR_DIFF_WARN) { c.warn(8, ("Built-in display EDID year differs from BIOS year", "Nam SX tam nen man hinh lech nam BIOS"), (&format!("Panel '{}' EDID year {py} vs BIOS year {by}.", d.name), &format!("Tam nen '{}' SX {py} trong khi BIOS nam {by}.", d.name)), ("Run the offline Display Test to verify uniformity, brightness, and refresh rate.", "Mo test Man hinh offline de kiem tra do deu mau, sang va tan so quet.")); }
        }
    }
    if pe.wifi_rssi_dbm.is_some_and(|r| r < Thresholds::WIFI_RSSI_WEAK_DBM) || pe.wifi_signal_pct.is_some_and(|p| p < Thresholds::WIFI_SIGNAL_WEAK_PCT) { c.warn(8, ("Weak Wi-Fi signal strength", "Tin hieu Wi-Fi yeu"), (&format!("RSSI: {}, Signal: {}.", opt(pe.wifi_rssi_dbm, " dBm"), opt(pe.wifi_signal_pct, "%")), &format!("RSSI: {}, Song: {}.", opt(pe.wifi_rssi_dbm, " dBm"), opt(pe.wifi_signal_pct, "%"))), ("Move closer to the router, try 5/6GHz band, or check Wi-Fi antenna leads.", "Lai gan router, thu bang tan 5/6GHz hoac kiem tra day ang-ten Wi-Fi.")); }
    let disp = if sp.displays.is_empty() { "N/A".into() } else { sp.displays.iter().map(|d| format!("{} {} {}Hz{}", d.name, d.resolution, d.refresh_rate_hz.unwrap_or(0), d.manufacture_year.map(|y| format!(" ({y})")).unwrap_or_default())).collect::<Vec<_>>().join(" | ") };
    let sig = pe.wifi_signal_pct.map(|p| format!("{p}%")).unwrap_or_else(|| opt(pe.wifi_rssi_dbm, " dBm"));
    let bt = match pe.bluetooth_present { Some(true) => "Yes", Some(false) => "No", None => "N/A" };
    c.m("Displays", "Man hinh", disp);
    c.m("Wi-Fi / Link", "Wi-Fi / Toc do", format!("{} | {sig} | {}", or_na(&pe.wifi_adapter), opt(pe.wifi_link_mbps, " Mbps")));
    c.m("BT / USB / Cam / Audio", "BT / USB / Cam / Am thanh", format!("BT:{bt} | USB:{} | Cam:{} | Audio:{}", pe.usb_device_count, pe.camera_names.len(), pe.audio_devices.len()));
    c.m("Device Errors", "Loi thiet bi", pe.problem_devices.len().to_string());
    c.finish(format!("{}: {}, {}: {}", lang.tr("Displays", "Man hinh"), sp.displays.len(), lang.tr("Device errors", "Loi thiet bi"), pe.problem_devices.len()))
}

pub fn evaluate_report(snapshot: RawSystemSnapshot, profile: ProfileMode, lang: Lang, benchmarks: ActiveBenchSuite) -> AuditReport {
    let device_kind = match profile { ProfileMode::Auto => snapshot.detect_device_kind(), ProfileMode::Desktop => DeviceKind::Desktop, ProfileMode::Laptop => DeviceKind::Laptop };
    let mut alerts = Vec::new();
    let components = match device_kind {
        DeviceKind::Desktop => vec![
            score_cpu(&snapshot, 20, lang, benchmarks.cpu.as_ref(), &mut alerts),
            score_ram(&snapshot, device_kind, 20, lang, benchmarks.ram.as_ref(), &mut alerts),
            score_gpu(&snapshot, 20, lang, &mut alerts),
            score_storage(&snapshot, 20, lang, benchmarks.disk.as_ref(), &mut alerts),
            score_board_power_os(&snapshot, device_kind, 10, lang, &mut alerts),
            score_network_display_io(&snapshot, device_kind, 10, lang, &mut alerts),
        ],
        DeviceKind::Laptop => vec![
            score_cpu(&snapshot, 16, lang, benchmarks.cpu.as_ref(), &mut alerts),
            score_ram(&snapshot, device_kind, 16, lang, benchmarks.ram.as_ref(), &mut alerts),
            score_gpu(&snapshot, 14, lang, &mut alerts),
            score_storage(&snapshot, 18, lang, benchmarks.disk.as_ref(), &mut alerts),
            score_battery(&snapshot, 16, lang, benchmarks.cpu.as_ref(), &mut alerts),
            score_board_power_os(&snapshot, device_kind, 10, lang, &mut alerts),
            score_network_display_io(&snapshot, device_kind, 10, lang, &mut alerts),
        ],
    };
    let w_sum: u32 = components.iter().map(|c| c.weight as u32).sum();
    let raw_pct = components.iter().map(|c| c.health_pct as u32 * c.weight as u32).sum::<u32>().checked_div(w_sum).unwrap_or(0).min(100) as u8;
    let health_pct = if alerts.iter().any(|a| a.severity == Severity::Critical) { raw_pct.min(Thresholds::CRITICAL_ALERT_CAP_PCT) } else { raw_pct };
    let mut recommendations = Vec::new();
    let mut push_tip = |t: String| { if !t.is_empty() && !recommendations.contains(&t) { recommendations.push(t); } };
    for a in &alerts { push_tip(a.action_tip.clone()); }
    if benchmarks.cpu.is_none() { push_tip(lang.tr("Run Deep Check (CPU/RAM/Disk benchmarks) to evaluate throttling, memory integrity, and real drive speed.", "Chay Deep Check (bench CPU/RAM/Disk) de kiem tra giam xung, loi bit RAM va toc do o cung thuc te.").into()); }
    if !snapshot.is_admin { push_tip(lang.tr("Re-run with Administrator privileges for full S.M.A.R.T counters and System Event Logs.", "Chay bang quyen Administrator de doc day du bo dem S.M.A.R.T va System Event Log.").into()); }
    let mut report = AuditReport { tool_version: env!("CARGO_PKG_VERSION").into(), device_kind, lang, snapshot, health_pct, components, alerts, recommendations, benchmarks, sha256_fingerprint: String::new() };
    report.sha256_fingerprint = sha256_hex(serde_json::to_string(&report).unwrap_or_default().as_bytes());
    report
}

#[cfg(test)]
mod tests {
    use super::evaluate_report;
    use crate::models::{ActiveBenchSuite, BatteryForensics, CheckStatus, ComponentId, CpuBenchResult, DeviceKind, DisplayPanel, GpuInfo, Lang, ProfileMode, RamBenchResult, RamStick, RawSystemSnapshot, Severity, StorageDisk, VolumeInfo};

    fn healthy_laptop() -> RawSystemSnapshot {
        let mut s = RawSystemSnapshot { collected_at_utc: "2026-01-01T00:00:00Z".into(), is_admin: true, trim_enabled: Some(true), ..Default::default() };
        s.specs.cpu_model = "Ryzen 7 7840U".into(); s.specs.cpu_cores = 8; s.specs.cpu_threads = 16; s.specs.bios_year = Some(2024); s.specs.is_portable_chassis = Some(true); s.specs.total_ram_gb = 32.0;
        s.specs.gpus.push(GpuInfo { name: "Radeon 780M".into(), vram_mb: Some(4096), error_code: 0, ..Default::default() });
        s.specs.displays.push(DisplayPanel { name: "BOE0A12".into(), manufacture_year: Some(2024), resolution: "2560x1600".into(), refresh_rate_hz: Some(120), ..Default::default() });
        s.battery = BatteryForensics { present: true, health_pct: Some(92.0), cycle_count: Some(120), is_charging: Some(false), ..Default::default() };
        s.disks.push(StorageDisk { model: "Samsung PM9A1".into(), size_gb: 1000.0, smart_status: "Healthy".into(), wear_pct: Some(5), available_spare_pct: Some(100), temperature_c: Some(38), power_on_hours: Some(800), ..Default::default() });
        s.volumes.push(VolumeInfo { mount: "C:".into(), total_gb: 950.0, free_gb: 400.0, free_pct: 42.1, ..Default::default() });
        s.stability.os_install_age_days = Some(180);
        s
    }

    #[test]
    fn desktop_6_parts_vs_laptop_7_parts_and_languages() {
        let lap = evaluate_report(healthy_laptop(), ProfileMode::Auto, Lang::En, ActiveBenchSuite::default());
        assert_eq!((lap.device_kind, lap.components.len(), lap.health_pct, lap.components.iter().map(|c| c.weight as u32).sum::<u32>()), (DeviceKind::Laptop, 7, 100, 100));
        assert_eq!(lap.components[4].name, "Battery & Charger");
        let mut desk = healthy_laptop(); desk.specs.is_portable_chassis = Some(false); desk.battery.present = false; desk.specs.displays[0].manufacture_year = Some(2019);
        let drep = evaluate_report(desk, ProfileMode::Auto, Lang::Vi, ActiveBenchSuite::default());
        assert_eq!((drep.device_kind, drep.components.len(), drep.health_pct, drep.components.iter().map(|c| c.weight as u32).sum::<u32>()), (DeviceKind::Desktop, 6, 100, 100));
        assert!(drep.alerts.is_empty() && drep.components[3].name == "O cung");
    }

    #[test]
    fn ram_xmp_underspeed_and_bit_error() {
        let mut s = healthy_laptop();
        s.specs.ram_sticks.push(RamStick { speed_mhz: Some(6000), configured_mhz: Some(4800), capacity_gb: 16.0, ..Default::default() });
        s.specs.ram_slots_total = Some(2);
        let bench = ActiveBenchSuite { ram: Some(RamBenchResult { tested_mb: 256, patterns_run: 4, bit_errors: 3, bandwidth_gb_s: 32.0, latency_ns: 68.0 }), ..Default::default() };
        let rep = evaluate_report(s, ProfileMode::Desktop, Lang::En, bench);
        let ram = rep.components.iter().find(|c| c.id == ComponentId::Ram).unwrap();
        assert_eq!(ram.health_pct, 16);
        assert!(rep.health_pct <= 49 && rep.alerts.iter().any(|a| a.component == ComponentId::Ram && a.title.contains("below rated speed")) && rep.alerts.iter().any(|a| a.component == ComponentId::Ram && a.severity == Severity::Critical));
    }

    #[test]
    fn gpu_tdr_4101_and_code_43() {
        let mut s = healthy_laptop(); s.specs.gpu_tdr_reset_count_30d = 1;
        let rw = evaluate_report(s.clone(), ProfileMode::Desktop, Lang::En, ActiveBenchSuite::default());
        let gw = rw.components.iter().find(|c| c.id == ComponentId::Gpu).unwrap();
        assert_eq!((gw.health_pct, gw.status), (85, CheckStatus::Warn));
        s.specs.gpu_tdr_reset_count_30d = 3; s.specs.gpus.push(GpuInfo { name: "RTX 4070".into(), error_code: 43, ..Default::default() });
        let rc = evaluate_report(s, ProfileMode::Desktop, Lang::En, ActiveBenchSuite::default());
        assert!(rc.health_pct <= 49 && rc.alerts.iter().any(|a| a.component == ComponentId::Gpu && a.title.contains("Code 43")) && rc.alerts.iter().any(|a| a.component == ComponentId::Gpu && a.title.contains("TDR 4101") && a.severity == Severity::Critical));
    }

    #[test]
    fn storage_low_free_space_and_trim_off() {
        let mut s = healthy_laptop(); s.volumes[0].free_pct = 5.5; s.trim_enabled = Some(false);
        let rep = evaluate_report(s, ProfileMode::Desktop, Lang::En, ActiveBenchSuite::default());
        let st = rep.components.iter().find(|c| c.id == ComponentId::Storage).unwrap();
        assert_eq!((st.health_pct, st.status), (72, CheckStatus::Fail));
        assert!(rep.alerts.iter().any(|a| a.component == ComponentId::Storage && a.title.contains("TRIM")) && rep.alerts.iter().any(|a| a.component == ComponentId::Storage && a.title.contains("< 8%")));
    }

    #[test]
    fn battery_wear_cycles_and_unplugged_drop() {
        let mut s = healthy_laptop(); s.battery.health_pct = Some(60.0); s.battery.cycle_count = Some(850);
        let bench = ActiveBenchSuite { cpu: Some(CpuBenchResult { duration_secs: 60, threads: 8, single_core_kops: 100.0, multi_boost_kops: 600.0, multi_sustained_kops: 550.0, throttle_drop_pct: 8.3, battery_before_pct: Some(80), battery_after_pct: Some(74), voltage_before_mv: None, voltage_after_mv: None, unplugged: true }), ..Default::default() };
        let rep = evaluate_report(s, ProfileMode::Laptop, Lang::En, bench);
        let bat = rep.components.iter().find(|c| c.id == ComponentId::Battery).unwrap();
        assert_eq!((bat.health_pct, bat.status), (15, CheckStatus::Fail));
    }

    #[test]
    fn sha256_covers_full_report_and_detects_tampering() {
        let mut rep = evaluate_report(healthy_laptop(), ProfileMode::Auto, Lang::En, ActiveBenchSuite::default());
        let orig = rep.sha256_fingerprint.clone();
        rep.sha256_fingerprint.clear();
        assert_eq!(orig, crate::sha256::sha256_hex(serde_json::to_string(&rep).unwrap().as_bytes()));
        rep.snapshot.battery.health_pct = Some(99.9);
        assert_ne!(orig, crate::sha256::sha256_hex(serde_json::to_string(&rep).unwrap().as_bytes()));
    }
}
