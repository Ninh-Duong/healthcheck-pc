#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::models::{BatteryForensics, DisplayPanel, GpuInfo, RamStick, RawSystemSnapshot, StorageDisk, VolumeInfo};
use crate::platform::smartctl::{find_smartctl, merge_smartctl_disks, query_smartctl_disks};
use serde_json::Value;
use std::fs::{self, File};
use std::{io::Read, path::PathBuf, thread, time::{Duration, SystemTime, UNIX_EPOCH}};

const MDM_DOMAINS: &[&str] = &[
    "iprofiles.apple.com", "mdmenrollment.apple.com", "deviceenrollment.apple.com",
    "gdmf.apple.com", "albert.apple.com", "axm-adm-enroll.apple.com", "axm-adm-mdm.apple.com",
];

struct MacosProbes {
    sp: super::CmdResult, bat: super::CmdResult, sys: super::CmdResult, vm: super::CmdResult, df: super::CmdResult,
    prof: super::CmdResult, sip: super::CmdResult, fv: super::CmdResult, nvram: super::CmdResult,
    sw: super::CmdResult, hn: super::CmdResult, up: super::CmdResult, smartctl: Option<Vec<StorageDisk>>,
}

fn run_parallel_macos_probes() -> MacosProbes {
    let cmd = |p, a, s| super::run_cmd_timeout(p, a, Duration::from_secs(s));
    let e = || super::CmdResult { ok: false, stdout: String::new(), stderr: String::new(), timed_out: false };
    thread::scope(|s| {
        let t_sp = s.spawn(|| cmd("system_profiler", &["SPHardwareDataType", "SPMemoryDataType", "SPDisplaysDataType", "SPNVMeDataType", "SPStorageDataType", "SPPowerDataType", "SPAirPortDataType", "SPBluetoothDataType", "SPCameraDataType", "SPAudioDataType", "SPUSBDataType", "-json"], 12));
        let t_hw = s.spawn(|| (cmd("ioreg", &["-rn", "AppleSmartBattery", "-w0"], 3), cmd("sysctl", &["hw.l2cachesize", "hw.l3cachesize", "hw.perflevel0.l2cachesize", "vm.swapusage", "hw.logicalcpu", "machdep.cpu.brand_string"], 3), cmd("vm_stat", &[], 3), cmd("df", &["-Pk", "/"], 3)));
        let t_sec = s.spawn(|| (cmd("profiles", &["status", "-type", "enrollment"], 3), cmd("csrutil", &["status"], 3), cmd("fdesetup", &["status"], 3), cmd("nvram", &["-p"], 3)));
        let t_os = s.spawn(|| (cmd("sw_vers", &[], 3), cmd("hostname", &[], 2), cmd("uptime", &[], 2)));
        let t_sc = s.spawn(|| find_smartctl().map(|p| query_smartctl_disks(&p)));
        let (bat, sys, vm, df) = t_hw.join().unwrap_or_else(|_| (e(), e(), e(), e()));
        let (prof, sip, fv, nvram) = t_sec.join().unwrap_or_else(|_| (e(), e(), e(), e()));
        let (sw, hn, up) = t_os.join().unwrap_or_else(|_| (e(), e(), e()));
        MacosProbes { sp: t_sp.join().unwrap_or_else(|_| e()), bat, sys, vm, df, prof, sip, fv, nvram, sw, hn, up, smartctl: t_sc.join().ok().flatten() }
    })
}

fn apply_macos_os_security(p: &MacosProbes, snap: &mut RawSystemSnapshot) {
    (snap.security.mdm_enrolled, snap.security.mdm_details) = parse_profiles_enrollment(&p.prof.stdout);
    if let Ok(hosts) = fs::read_to_string("/etc/hosts") { snap.security.hosts_mdm_bypass_domains = detect_mdm_hosts_bypass(&hosts); }
    if p.sip.ok { let low = p.sip.stdout.to_ascii_lowercase(); snap.security.tpm_or_sip = if low.contains("enabled") { "SIP: Enabled".into() } else if low.contains("disabled") { "SIP: Disabled".into() } else { p.sip.stdout.trim().into() }; }
    if p.fv.ok { snap.security.bitlocker_or_filevault = p.fv.stdout.trim().into(); }
    if p.nvram.ok { snap.security.find_my_or_activation_lock = Some(p.nvram.stdout.contains("fmm-mobileme-token-FMM")); }
    if p.sw.ok {
        let (mut n, mut v, mut b) = (String::new(), String::new(), String::new());
        for (k, val) in p.sw.stdout.lines().filter_map(|l| l.split_once(':')) { match k.trim() { "ProductName" => n = val.trim().into(), "ProductVersion" => v = val.trim().into(), "BuildVersion" => b = val.trim().into(), _ => {} } }
        snap.specs.os_name = if n.is_empty() { "macOS".into() } else { n };
        snap.specs.os_version = if b.is_empty() { v } else { format!("{v} ({b})") };
    }
    if p.hn.ok { snap.specs.hostname = p.hn.stdout.trim().into(); }
    if p.up.ok { snap.specs.uptime_hours = parse_uptime_hours(&p.up.stdout); }
}

pub fn collect() -> RawSystemSnapshot {
    let mut snap = RawSystemSnapshot { collected_at_utc: super::current_utc_iso8601(), os_family: "macos".into(), is_admin: super::is_elevated(), ..Default::default() };
    snap.specs.arch = std::env::consts::ARCH.into();
    snap.specs.manufacturer = "Apple".into();
    let p = run_parallel_macos_probes();
    if p.sp.ok && !p.sp.stdout.is_empty() { parse_system_profiler_json(&p.sp.stdout, &mut snap); }
    else { snap.notes.push(if p.sp.timed_out { "system_profiler timed out (12s).".into() } else { format!("system_profiler error: {}", p.sp.stderr.trim()) }); }
    if p.bat.ok { let prev = snap.battery.adapter_watts; snap.battery = parse_ioreg_battery(&p.bat.stdout); if snap.battery.adapter_watts.is_none() { snap.battery.adapter_watts = prev; } }
    if !p.sys.stdout.is_empty() { parse_macos_sysctl(&p.sys.stdout, &mut snap); }
    if p.vm.ok && !p.vm.stdout.is_empty() { parse_vm_stat(&p.vm.stdout, &mut snap); }
    if p.df.ok && !p.df.stdout.is_empty() { snap.volumes = parse_df_pk(&p.df.stdout); }
    apply_macos_os_security(&p, &mut snap);
    scan_mac_panics(&mut snap);
    if let Ok(ts) = fs::metadata("/var/db/.AppleSetupDone").and_then(|m| m.created().or_else(|_| m.modified())) {
        if let Ok(u) = ts.duration_since(UNIX_EPOCH) { snap.stability.os_install_date = Some(super::format_unix_utc(u.as_secs())); }
        if let Ok(age) = SystemTime::now().duration_since(ts) { snap.stability.os_install_age_days = Some(age.as_secs() / 86_400); }
    }
    if let Some(sc_disks) = p.smartctl { snap.smartctl_available = true; merge_smartctl_disks(&mut snap.disks, sc_disks); }
    else { snap.notes.push("smartctl not found: run `brew install smartmontools` or place portable smartctl next to this binary for Apple Silicon SSD TBW, Power-On Hours, and Wear %.".into()); }
    snap
}

pub fn sample_battery_quick() -> (Option<u8>, Option<u32>, Option<bool>) {
    let res = super::run_cmd_timeout("ioreg", &["-rn", "AppleSmartBattery", "-w0"], Duration::from_secs(3));
    if !res.ok { return (None, None, None); }
    let b = parse_ioreg_battery(&res.stdout);
    (b.charge_pct, b.voltage_mv, b.is_charging)
}

pub fn parse_ioreg_battery(raw: &str) -> BatteryForensics {
    let mut b = BatteryForensics::default();
    let pos = |k| ioreg_i64(raw, k).filter(|&v| v > 0).map(|v| v as u64);
    let nonneg = |k| ioreg_i64(raw, k).filter(|&v| v >= 0).map(|v| v as u64);
    let (design, max_cap, cur_cap) = (pos("DesignCapacity"), pos("MaxCapacity"), nonneg("CurrentCapacity"));
    let raw_max = pos("AppleRawMaxCapacity").or(max_cap);
    let (cycles, voltage) = (nonneg("CycleCount").map(|v| v as u32), pos("Voltage").map(|v| v as u32));
    let (inst_amp, charging) = (ioreg_i64(raw, "InstantAmperage"), ioreg_val(raw, "IsCharging").map(|v| v.eq_ignore_ascii_case("Yes")));
    b.present = ioreg_val(raw, "BatteryInstalled").map(|v| v.eq_ignore_ascii_case("Yes")).unwrap_or(design.is_some() || raw_max.is_some() || cycles.is_some());
    if !b.present { b.status_text = "No Battery".into(); return b; }
    b.capacity_unit = "mAh".into();
    (b.design_capacity_mwh, b.full_charge_capacity_mwh, b.cycle_count, b.is_charging, b.voltage_mv) = (design, raw_max, cycles, charging, voltage);
    b.health_pct = design.zip(raw_max).map(|(d, m)| (m as f64 * 100.0) / d as f64);
    b.charge_pct = match (cur_cap, max_cap) {
        (Some(c), Some(m)) if m > 0 => Some(((c * 100) / m).min(100) as u8),
        (Some(c), None) if c <= 100 => Some(c as u8),
        _ => None,
    };
    b.power_watts = voltage.zip(inst_amp).map(|(v, a)| (v as f64 * a.unsigned_abs() as f64) / 1_000_000.0);
    b.adapter_watts = ioreg_val(raw, "AdapterDetails").and_then(|l| l.find("\"Watts\"").and_then(|i| parse_u32(l[i + 7..].trim_start_matches([' ', '=']))));
    b.status_text = match charging { Some(true) => "Charging", Some(false) if b.charge_pct == Some(100) => "Charged / AC", Some(false) => "Discharging", None => "Unknown" }.into();
    b
}

pub fn detect_mdm_hosts_bypass(hosts_content: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in hosts_content.lines() {
        let mut parts = line.split('#').next().unwrap_or("").split_whitespace();
        let Some(ip) = parts.next() else { continue };
        if !(ip == "0.0.0.0" || ip == "::1" || ip == "::" || ip.starts_with("127.")) { continue; }
        for host in parts {
            let h = host.trim_end_matches('.').to_ascii_lowercase();
            if MDM_DOMAINS.iter().any(|&d| h == d || h.ends_with(&format!(".{d}"))) && !found.contains(&h) { found.push(h); }
        }
    }
    found
}

pub fn parse_profiles_enrollment(raw: &str) -> (Option<bool>, String) {
    let (mut dep, mut mdm, mut parts) = (None, None, Vec::new());
    let yn = |s: &str| if s.starts_with("yes") { Some(true) } else if s.starts_with("no") { Some(false) } else { None };
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let low = line.to_ascii_lowercase();
        if let Some(v) = low.strip_prefix("enrolled via dep:") { dep = yn(v.trim()); parts.push(line.to_string()); }
        else if let Some(v) = low.strip_prefix("mdm enrollment:") { mdm = yn(v.trim()); parts.push(line.to_string()); }
    }
    let enrolled = match (dep, mdm) { (Some(true), _) | (_, Some(true)) => Some(true), (Some(false), _) | (_, Some(false)) => Some(false), _ => None };
    (enrolled, if parts.is_empty() { raw.trim().into() } else { parts.join(" | ") })
}

fn parse_sp_hardware_and_memory(v: &Value, snap: &mut RawSystemSnapshot) {
    if let Some(hw) = jarr(v, "SPHardwareDataType").first() {
        let (name, model) = (jstr(hw, "machine_name"), jstr(hw, "machine_model"));
        snap.specs.model = match (name.is_empty(), model.is_empty()) { (false, false) => format!("{name} ({model})"), (false, true) => name, _ => model };
        let m_low = snap.specs.model.to_ascii_lowercase();
        if m_low.contains("macbook") { snap.specs.is_portable_chassis = Some(true); }
        else if ["mac mini", "imac", "mac studio", "mac pro"].iter().any(|k| m_low.contains(k)) { snap.specs.is_portable_chassis = Some(false); }
        snap.specs.cpu_model = jstr_any(hw, &["chip_type", "cpu_type"]);
        if let Some(c) = j_u32(hw, "total_number_of_cores").or_else(|| j_u32(hw, "number_processors")) { (snap.specs.cpu_cores, snap.specs.cpu_threads) = (c, c); }
        snap.specs.serial_number = jstr(hw, "serial_number");
        snap.specs.bios_version = jstr_any(hw, &["boot_rom_version", "os_loader_version"]);
        if let Some(gb) = parse_size_gb(&jstr(hw, "physical_memory")) { snap.specs.total_ram_gb = gb; }
    }
    let mut dimm_slots = 0u32;
    for m in jarr(v, "SPMemoryDataType") {
        let items = jarr(m, "_items");
        if !items.is_empty() {
            dimm_slots += items.len() as u32;
            for d in items {
                if let Some(cap) = parse_size_gb(&jstr(d, "dimm_size")).filter(|&c| c > 0.0) {
                    snap.specs.ram_sticks.push(RamStick {
                        slot: jstr(d, "_name"), manufacturer: jstr(d, "dimm_manufacturer"), part_number: jstr(d, "dimm_part_number"),
                        capacity_gb: cap, speed_mhz: parse_u32(&jstr(d, "dimm_speed")), configured_mhz: None, memory_type: jstr(d, "dimm_type"),
                    });
                }
            }
        } else if let Some(cap) = parse_size_gb(&jstr(m, "SPMemoryDataType")) {
            if snap.specs.total_ram_gb == 0.0 { snap.specs.total_ram_gb = cap; }
            snap.specs.ram_sticks.push(RamStick { slot: "Unified".into(), manufacturer: jstr(m, "dimm_manufacturer"), capacity_gb: cap, memory_type: jstr(m, "dimm_type"), ..Default::default() });
        }
    }
    if dimm_slots > 0 { snap.specs.ram_slots_total = Some(dimm_slots); }
    snap.specs.memory.channel_mode = if snap.specs.ram_sticks.iter().any(|s| s.slot == "Unified") || snap.specs.cpu_model.to_ascii_lowercase().contains("apple") { "Unified".into() }
        else if snap.specs.ram_sticks.len() >= 2 { "Dual-Channel".into() }
        else if snap.specs.ram_sticks.len() == 1 { "Single-Channel".into() } else { String::new() };
}

fn parse_sp_displays_and_storage(v: &Value, snap: &mut RawSystemSnapshot) {
    for g in jarr(v, "SPDisplaysDataType") {
        let gname = jstr_any(g, &["sppci_model", "_name"]);
        if !gname.is_empty() { snap.specs.gpus.push(GpuInfo { name: gname, vram_mb: parse_size_gb(&jstr(g, "spdisplays_vram")).map(|gb| (gb * 1024.0) as u64), status: "OK".into(), ..Default::default() }); }
        for d in jarr(g, "spdisplays_ndrvs") {
            let res = jstr_any(d, &["_spdisplays_resolution", "_spdisplays_pixels"]);
            let hz = res.split('@').nth(1).and_then(parse_f64).map(|n| n.round() as u32);
            snap.specs.displays.push(DisplayPanel { name: jstr(d, "_name"), resolution: res, refresh_rate_hz: hz, ..Default::default() });
        }
    }
    for c in jarr(v, "SPNVMeDataType") {
        for d in jarr(c, "_items") {
            let gb = d.get("size_in_bytes").and_then(Value::as_u64).map(|b| b as f64 / 1e9).or_else(|| parse_size_gb(&jstr(d, "size"))).unwrap_or(0.0);
            let ts = jstr(d, "trim_support");
            if ts.eq_ignore_ascii_case("yes") { snap.trim_enabled = Some(true); }
            else if ts.eq_ignore_ascii_case("no") && snap.trim_enabled.is_none() { snap.trim_enabled = Some(false); }
            snap.disks.push(StorageDisk { model: jstr_any(d, &["device_model", "_name"]), bus_type: "NVMe".into(), media_type: "SSD (NVMe)".into(), size_gb: gb, smart_status: normalize_smart(&jstr(d, "smart_status")), source: "system_profiler".into(), ..Default::default() });
        }
    }
    if snap.disks.is_empty() {
        let mut seen = Vec::new();
        for vol in jarr(v, "SPStorageDataType") {
            let Some(pd) = vol.get("physical_drive") else { continue };
            let model = jstr_any(pd, &["media_name", "device_name"]);
            if model.is_empty() || seen.contains(&model) { continue; }
            seen.push(model.clone());
            snap.disks.push(StorageDisk { model, bus_type: jstr(pd, "protocol"), media_type: jstr(pd, "medium_type").to_ascii_uppercase(), size_gb: vol.get("size_in_bytes").and_then(Value::as_u64).map(|b| b as f64 / 1e9).unwrap_or(0.0), smart_status: normalize_smart(&jstr(pd, "smart_status")), source: "system_profiler".into(), ..Default::default() });
        }
    }
}

fn parse_sp_power_and_peripherals(v: &Value, snap: &mut RawSystemSnapshot) {
    for p in jarr(v, "SPPowerDataType") { if snap.battery.adapter_watts.is_none() { snap.battery.adapter_watts = j_u32(p, "sppower_ac_charger_watts"); } }
    for entry in jarr(v, "SPAirPortDataType") {
        if let Some(i) = jarr(entry, "spairport_airport_interfaces").first() {
            snap.peripherals.wifi_adapter = jstr(i, "_name");
            if let Some(net) = i.get("spairport_current_network_information") {
                snap.peripherals.wifi_rssi_dbm = jstr(net, "spairport_signal_noise").split('/').next().and_then(parse_i32);
                snap.peripherals.wifi_link_mbps = j_u32(net, "spairport_network_rate");
            }
        }
    }
    if !jarr(v, "SPBluetoothDataType").is_empty() { snap.peripherals.bluetooth_present = Some(true); }
    for c in jarr(v, "SPCameraDataType") { let n = jstr(c, "_name"); if !n.is_empty() { snap.peripherals.camera_names.push(n); } }
    for a in jarr(v, "SPAudioDataType") { for item in jarr(a, "_items") { let n = jstr(item, "_name"); if !n.is_empty() { snap.peripherals.audio_devices.push(n); } } }
    snap.peripherals.usb_device_count = jarr(v, "SPUSBDataType").iter().map(count_usb).sum();
}

pub fn parse_system_profiler_json(raw: &str, snap: &mut RawSystemSnapshot) {
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
    parse_sp_hardware_and_memory(&v, snap);
    parse_sp_displays_and_storage(&v, snap);
    parse_sp_power_and_peripherals(&v, snap);
}

pub fn parse_macos_sysctl(raw: &str, snap: &mut RawSystemSnapshot) {
    let (mut perf_l2, mut std_l2) = (None, None);
    let to_kb = |v| parse_u64(v).filter(|&b| b > 0).map(|b| (b / 1024) as u32);
    for (k, v) in raw.lines().filter_map(|l| l.split_once(':')) {
        match (k.trim(), v.trim()) {
            ("hw.perflevel0.l2cachesize", v) => perf_l2 = to_kb(v),
            ("hw.l2cachesize", v) => std_l2 = to_kb(v),
            ("hw.l3cachesize", v) => if let Some(kb) = to_kb(v) { snap.specs.cpu_l3_kb = Some(kb); },
            ("vm.swapusage", v) => (snap.specs.memory.swap_total_mb, snap.specs.memory.swap_used_mb) = (parse_swap_mb(v, "total"), parse_swap_mb(v, "used")),
            ("hw.logicalcpu", v) => if let Some(n) = parse_u32(v).filter(|&n| n > 0) { snap.specs.cpu_threads = n; if snap.specs.cpu_cores == 0 { snap.specs.cpu_cores = n; } },
            ("machdep.cpu.brand_string", v) if snap.specs.cpu_model.is_empty() && !v.is_empty() => snap.specs.cpu_model = v.into(),
            _ => {}
        }
    }
    if let Some(l2) = perf_l2.or(std_l2) { snap.specs.cpu_l2_kb = Some(l2); }
}

pub fn parse_vm_stat(raw: &str, snap: &mut RawSystemSnapshot) {
    let (mut page_sz, mut active, mut wired, mut comp) = (4096u64, 0u64, 0u64, 0u64);
    for line in raw.lines() {
        if let Some(rest) = line.split("page size of").nth(1) { if let Some(n) = parse_u64(rest).filter(|&p| p > 0) { page_sz = n; } }
        else if let Some((k, v)) = line.split_once(':') {
            let n = parse_u64(v).unwrap_or(0);
            match k.trim() { "Pages active" => active = n, "Pages wired down" => wired = n, "Pages occupied by compressor" => comp = n, _ => {} }
        }
    }
    let used_pages = active + wired + comp;
    if used_pages > 0 {
        let used_gb = (used_pages as f64 * page_sz as f64) / 1_073_741_824.0;
        snap.specs.memory.used_gb = Some(used_gb);
        if snap.specs.total_ram_gb > 0.0 { snap.specs.memory.used_pct = Some(((used_gb / snap.specs.total_ram_gb) * 100.0).clamp(0.0, 100.0)); }
    }
}

pub fn parse_df_pk(raw: &str) -> Vec<VolumeInfo> {
    raw.lines().filter(|l| !l.trim().is_empty()).skip(1).filter_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        let (total_kb, avail_kb): (u64, u64) = (cols.get(1)?.parse().ok()?, cols.get(3)?.parse().ok()?);
        if cols.len() < 6 || total_kb == 0 { return None; }
        Some(VolumeInfo { mount: cols[5..].join(" "), total_gb: total_kb as f64 / 1_048_576.0, free_gb: avail_kb as f64 / 1_048_576.0, free_pct: ((avail_kb as f64 * 100.0) / total_kb as f64).clamp(0.0, 100.0), ..Default::default() })
    }).collect()
}

fn scan_mac_panics(snap: &mut RawSystemSnapshot) {
    let mut dirs = vec![PathBuf::from("/Library/Logs/DiagnosticReports")];
    if let Ok(home) = std::env::var("HOME") { dirs.push(PathBuf::from(home).join("Library/Logs/DiagnosticReports")); }
    let cutoff = SystemTime::now().checked_sub(Duration::from_secs(30 * 86_400)).unwrap_or(UNIX_EPOCH);
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let Ok(mtime) = meta.modified() else { continue };
            if !meta.is_file() || mtime < cutoff { continue; }
            let fname = entry.file_name().to_string_lossy().into_owned();
            let low = fname.to_ascii_lowercase();
            if low.contains("gpurestart") || low.contains("watchdog") { snap.specs.gpu_tdr_reset_count_30d += 1; }
            let path = entry.path();
            if !matches!(path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str(), "panic" | "ips") { continue; }
            let mut is_panic = low.contains("panic");
            if !is_panic {
                let mut buf = [0u8; 512];
                if let Ok(n) = File::open(&path).and_then(|mut f| f.read(&mut buf)) {
                    let h = String::from_utf8_lossy(&buf[..n]);
                    is_panic = h.contains("\"bug_type\":\"210\"") || h.contains("\"bug_type\": \"210\"") || h.contains("\"bug_type\" : \"210\"");
                }
            }
            if is_panic {
                snap.stability.mac_panic_count += 1;
                if snap.stability.recent_crash_summaries.len() < 5 {
                    let ts = mtime.duration_since(UNIX_EPOCH).map(|d| super::format_unix_utc(d.as_secs())).unwrap_or_default();
                    snap.stability.recent_crash_summaries.push(format!("[{}] {fname}", &ts[..10.min(ts.len())]));
                }
            }
        }
    }
}

fn ioreg_val<'a>(raw: &'a str, k: &str) -> Option<&'a str> { let p = format!("\"{k}\" ="); raw.lines().map(|l| l.trim_start_matches([' ', '\t', '|']).trim_end()).find_map(|l| l.strip_prefix(&p).map(str::trim)) }
fn ioreg_i64(raw: &str, k: &str) -> Option<i64> { let v = ioreg_val(raw, k)?; v.parse::<i64>().ok().or_else(|| v.parse::<u64>().ok().map(|u| u as i64)) }
fn jarr<'a>(v: &'a Value, k: &str) -> &'a [Value] { v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) }
fn jstr(v: &Value, k: &str) -> String { v.get(k).and_then(Value::as_str).unwrap_or("").trim().into() }
fn jstr_any(v: &Value, ks: &[&str]) -> String { ks.iter().map(|k| jstr(v, k)).find(|s| !s.is_empty()).unwrap_or_default() }
fn j_u32(v: &Value, k: &str) -> Option<u32> { v.get(k).and_then(|x| x.as_u64().map(|n| n as u32).or_else(|| x.as_str().and_then(parse_u32))) }
fn parse_f64(s: &str) -> Option<f64> { s.split(|c: char| !c.is_ascii_digit() && c != '.').find(|t| !t.is_empty())?.parse().ok() }
fn parse_u32(s: &str) -> Option<u32> { s.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty())?.parse().ok() }
fn parse_u64(s: &str) -> Option<u64> { s.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty())?.parse().ok() }
fn parse_swap_mb(s: &str, key: &str) -> Option<u64> {
    let tok = s.split(key).nth(1)?.trim_start_matches([' ', '=']).split_whitespace().next()?.trim_end_matches(',');
    let (n, u) = (parse_f64(tok)?, tok.to_ascii_uppercase());
    Some((if u.ends_with('G') || u.ends_with("GB") { n * 1024.0 } else if u.ends_with('K') || u.ends_with("KB") { n / 1024.0 } else { n }).round() as u64)
}
fn parse_size_gb(s: &str) -> Option<f64> { let n = parse_f64(s)?; let u = s.to_ascii_uppercase(); Some(if u.contains("TB") { n * 1000.0 } else if u.contains("MB") { n / 1024.0 } else { n }) }
fn parse_i32(s: &str) -> Option<i32> { let mut o = String::new(); for c in s.trim().chars() { if c.is_ascii_digit() || (c == '-' && o.is_empty()) { o.push(c); } else if !o.is_empty() { break; } } o.parse().ok() }
fn normalize_smart(s: &str) -> String { match s.trim().to_ascii_lowercase().as_str() { "verified" => "Healthy (Verified)".into(), "failing" => "FAILING".into(), "" => "Unknown".into(), _ => s.trim().into() } }
fn count_usb(n: &Value) -> u32 { jarr(n, "_items").iter().map(|i| 1 + count_usb(i)).sum() }
fn parse_uptime_hours(raw: &str) -> Option<f64> {
    let mut h = 0.0;
    for seg in raw.split("up ").nth(1)?.split("user").next().unwrap_or("").split(',').map(str::trim) {
        if seg.contains("day") { if let Some(d) = parse_u32(seg) { h += d as f64 * 24.0; } }
        else if let Some((hr, mn)) = seg.split_once(':') { if let (Ok(hv), Ok(mv)) = (hr.trim().parse::<f64>(), mn.trim().parse::<f64>()) { h += hv + mv / 60.0; } }
        else if seg.contains("min") { if let Some(m) = parse_u32(seg) { h += m as f64 / 60.0; } }
        else if seg.contains("hr") { if let Some(hr) = parse_u32(seg) { h += hr as f64; } }
    }
    (h > 0.0).then_some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apple_silicon_ioreg_battery_real_health_and_adapter() {
        let raw = "+-o AppleSmartBattery <class AppleSmartBattery>\n{\n\"BatteryInstalled\" = Yes\n\"IsCharging\" = No\n\"CurrentCapacity\" = 82\n\"MaxCapacity\" = 100\n\
            \"DesignCapacity\" = 6075\n\"AppleRawMaxCapacity\" = 5468\n\"CycleCount\" = 142\n\"Voltage\" = 12350\n\
            \"InstantAmperage\" = 18446744073709550166\n\"AdapterDetails\" = {\"AdapterID\"=28672,\"Watts\"=67,\"Voltage\"=20000}\n\"BatteryData\" = {\"Voltage\"=4100,\"DesignCapacity\"=9999}\n}";
        let b = parse_ioreg_battery(raw);
        assert!(b.present && (b.health_pct.unwrap() - 90.008).abs() < 0.05 && (b.power_watts.unwrap() - 17.9075).abs() < 0.01);
        assert_eq!((b.design_capacity_mwh, b.full_charge_capacity_mwh, b.cycle_count, b.charge_pct, b.voltage_mv, b.adapter_watts, b.is_charging), (Some(6075), Some(5468), Some(142), Some(82), Some(12350), Some(67), Some(false)));
        let intel = parse_ioreg_battery("\"DesignCapacity\" = 5000\n\"MaxCapacity\" = 4000\n\"CurrentCapacity\" = 2000\n\"Voltage\" = 12000\n\"InstantAmperage\" = -1000\n");
        assert!((intel.health_pct.unwrap() - 80.0).abs() < 0.01 && intel.charge_pct == Some(50) && (intel.power_watts.unwrap() - 12.0).abs() < 0.01);
    }

    #[test]
    fn detects_mdm_hosts_bypass_and_profiles_enrollment() {
        let hosts = "127.0.0.1 localhost\n# 0.0.0.0 mdmenrollment.apple.com\n0.0.0.0 iprofiles.apple.com # hide\n127.0.0.1 albert.apple.com axm-adm-enroll.apple.com\n::1 gdmf.apple.com\n";
        assert_eq!(detect_mdm_hosts_bypass(hosts), vec!["iprofiles.apple.com", "albert.apple.com", "axm-adm-enroll.apple.com", "gdmf.apple.com"]);
        assert_eq!(parse_profiles_enrollment("Enrolled via DEP: No\nMDM enrollment: No\n").0, Some(false));
        let (flag, details) = parse_profiles_enrollment("Enrolled via DEP: Yes\nMDM enrollment: Yes (User Approved)\n");
        assert!(flag == Some(true) && details.contains("User Approved"));
    }

    #[test]
    fn parses_system_profiler_json_trim_and_channel_mode() {
        let fixture = r#"{"SPHardwareDataType":[{"machine_name":"MacBook Pro","machine_model":"Mac14,9","chip_type":"Apple M2 Pro","number_processors":"proc 10:6:4","serial_number":"C02TEST12345","physical_memory":"16 GB","os_loader_version":"10151.121.1"}],
            "SPMemoryDataType":[{"SPMemoryDataType":"16 GB","dimm_type":"LPDDR5","dimm_manufacturer":"Hynix"}],
            "SPDisplaysDataType":[{"sppci_model":"Apple M2 Pro","spdisplays_ndrvs":[{"_name":"Color LCD","_spdisplays_resolution":"3024 x 1964 @ 120.00Hz"}]}],
            "SPNVMeDataType":[{"_items":[{"device_model":"APPLE SSD AP0512Z","size_in_bytes":500277792768,"smart_status":"Verified","trim_support":"Yes"}]}],
            "SPAirPortDataType":[{"spairport_airport_interfaces":[{"_name":"en0","spairport_current_network_information":{"spairport_signal_noise":"-52 dBm / -91 dBm","spairport_network_rate":866}}]}],
            "SPBluetoothDataType":[{"controller_properties":{"controller_state":"attrib_on"}}],"SPCameraDataType":[{"_name":"FaceTime HD Camera"}],
            "SPAudioDataType":[{"_items":[{"_name":"MacBook Pro Speakers"},{"_name":"MacBook Pro Microphone"}]}],
            "SPUSBDataType":[{"_name":"USB31Bus","_items":[{"_name":"USB Hub","_items":[{"_name":"Logitech Receiver"}]}]}]}"#;
        let mut snap = RawSystemSnapshot::default();
        parse_system_profiler_json(fixture, &mut snap);
        assert_eq!((snap.specs.model.as_str(), snap.specs.cpu_model.as_str(), snap.specs.cpu_cores, snap.specs.serial_number.as_str()), ("MacBook Pro (Mac14,9)", "Apple M2 Pro", 10, "C02TEST12345"));
        assert!((snap.specs.total_ram_gb - 16.0).abs() < 0.01 && snap.specs.memory.channel_mode == "Unified" && snap.trim_enabled == Some(true));
        assert_eq!((snap.specs.displays[0].refresh_rate_hz, snap.disks[0].model.as_str(), snap.disks[0].smart_status.as_str()), (Some(120), "APPLE SSD AP0512Z", "Healthy (Verified)"));
        assert_eq!((snap.peripherals.wifi_rssi_dbm, snap.peripherals.wifi_link_mbps, snap.peripherals.bluetooth_present, snap.peripherals.usb_device_count), (Some(-52), Some(866), Some(true), 2));
        assert!((parse_uptime_hours("14:32  up 2 days,  3:30, 2 users, load averages: 1.0").unwrap() - 51.5).abs() < 0.01);
        let (mut dual, mut single) = (RawSystemSnapshot::default(), RawSystemSnapshot::default());
        parse_system_profiler_json(r#"{"SPHardwareDataType":[{"cpu_type":"Intel Core i7"}],"SPMemoryDataType":[{"_items":[{"_name":"BANK 0","dimm_size":"8 GB"},{"_name":"BANK 1","dimm_size":"8 GB"}]}]}"#, &mut dual);
        parse_system_profiler_json(r#"{"SPHardwareDataType":[{"cpu_type":"Intel Core i5"}],"SPMemoryDataType":[{"_items":[{"_name":"BANK 0","dimm_size":"8 GB"},{"_name":"BANK 1","dimm_size":"Empty"}]}]}"#, &mut single);
        assert_eq!((dual.specs.memory.channel_mode.as_str(), single.specs.memory.channel_mode.as_str(), dual.specs.ram_slots_total), ("Dual-Channel", "Single-Channel", Some(2)));
    }

    #[test]
    fn parses_sysctl_vm_stat_and_df_pk() {
        let mut snap = RawSystemSnapshot::default();
        snap.specs.total_ram_gb = 16.0;
        parse_macos_sysctl("hw.l2cachesize: 4194304\nhw.perflevel0.l2cachesize: 16777216\nhw.l3cachesize: 12582912\nvm.swapusage: total = 2048.00M  used = 512.00M  free = 1536.00M  (encrypted)\nhw.logicalcpu: 10\nmachdep.cpu.brand_string: Apple M2 Pro\n", &mut snap);
        assert_eq!((snap.specs.cpu_l2_kb, snap.specs.cpu_l3_kb, snap.specs.cpu_threads, snap.specs.cpu_model.as_str()), (Some(16384), Some(12288), 10, "Apple M2 Pro"));
        assert_eq!((snap.specs.memory.swap_total_mb, snap.specs.memory.swap_used_mb), (Some(2048), Some(512)));
        let mut intel = RawSystemSnapshot::default();
        parse_macos_sysctl("hw.l2cachesize: 262144\nvm.swapusage: total = 4.00G  used = 1.50G  free = 2.50G\n", &mut intel);
        assert_eq!((intel.specs.cpu_l2_kb, intel.specs.memory.swap_total_mb, intel.specs.memory.swap_used_mb), (Some(256), Some(4096), Some(1536)));
        parse_vm_stat("Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages active: 262144.\nPages wired down: 131072.\nPages occupied by compressor: 131072.\n", &mut snap);
        assert!((snap.specs.memory.used_gb.unwrap() - 8.0).abs() < 0.01 && (snap.specs.memory.used_pct.unwrap() - 50.0).abs() < 0.01);
        let vols = parse_df_pk("Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s1s1 419430400 10485760 209715200 5% /\n");
        assert!(vols.len() == 1 && vols[0].mount == "/" && (vols[0].total_gb - 400.0).abs() < 0.01 && (vols[0].free_gb - 200.0).abs() < 0.01 && (vols[0].free_pct - 50.0).abs() < 0.01);
    }
}
