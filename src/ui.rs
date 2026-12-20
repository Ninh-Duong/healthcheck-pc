use crate::models::{ActiveBenchSuite, AuditReport, ComponentId, DeviceKind, Lang, ProfileMode, Thresholds};
use crate::{benchmarks, platform, report, scoring, views};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute};
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    FullDeepCheck, Cpu, Ram, Gpu, Storage, Battery, BoardPower, NetIo, OfflineSuite, Export, ToggleProfile, ToggleLang, Exit,
}

struct MenuItem { key: char, action: MenuAction, en: &'static str, vi: &'static str }

struct MenuState<'a> { profile_mode: ProfileMode, active_kind: DeviceKind, lang: Lang, cached: Option<AuditReport>, out_dir: &'a Path }

const DESKTOP_MENU: &[MenuItem] = &[
    MenuItem { key: '1', action: MenuAction::FullDeepCheck, en: "Full Device Deep Check — All 6 Parts (~25s Active CPU/RAM/Disk)", vi: "Check Tong The 6 Bo Phan Desktop (~25s Deep Active CPU/RAM/O Cung)" },
    MenuItem { key: '2', action: MenuAction::Cpu, en: "Check CPU Only (Cache, WHEA + Single/Multi & Throttling Test)", vi: "Check Rieng CPU (Cache, WHEA + Test Don/Da Nhan & Tan Nhiet)" },
    MenuItem { key: '3', action: MenuAction::Ram, en: "Check RAM Only (Slots, Channel, XMP, Swap + 4-Pattern & GB/s)", vi: "Check Rieng RAM (Khe, Kenh Doi, XMP, Swap + Test 4-Mau & GB/s)" },
    MenuItem { key: '4', action: MenuAction::Gpu, en: "Check GPU Only (True 64-bit VRAM, Temp, TDR 4101 + WebGL2 Stress)", vi: "Check Rieng GPU (VRAM 64-bit That, Nhiet, Loi TDR 4101 + Stress)" },
    MenuItem { key: '5', action: MenuAction::Storage, en: "Check Storage Only (SMART, Spare, Free %, TRIM + Seq & 4K IOPS)", vi: "Check Rieng O Cung (SMART, Spare, Dung Luong Trong, TRIM + 4K IOPS)" },
    MenuItem { key: '6', action: MenuAction::BoardPower, en: "Check Board, Power (PSU/KP41) & OS Stability / Security", vi: "Check Mainboard, Nguon (PSU/KP41), On Dinh OS & Bao Mat" },
    MenuItem { key: '7', action: MenuAction::NetIo, en: "Check Network, Monitors (EDID/Hz), Speaker Bass & CMD Keyboard", vi: "Check Mang, Man Hinh (EDID/Hz), Loa Am Tram & Ban Phim CMD" },
    MenuItem { key: '8', action: MenuAction::OfflineSuite, en: "Open Offline Suite (Monitor/Hz, Keyboard, Cam/Mic, Mouse, GPU Stress)", vi: "Mo Bo Test Offline (Man/Hz, Phim, Cam/Mic, Chuot, GPU WebGL2)" },
    MenuItem { key: '9', action: MenuAction::Export, en: "Export Full Health Report to ./reports/ (HTML + JSON + SHA-256)", vi: "Xuat Bao Cao Suc Khoe vao ./reports/ (HTML + JSON + SHA-256)" },
    MenuItem { key: 'p', action: MenuAction::ToggleProfile, en: "Switch Workflow Profile (Desktop PC <-> Laptop)", vi: "Chuyen Che Do (Desktop PC <-> Laptop)" },
    MenuItem { key: 'l', action: MenuAction::ToggleLang, en: "Switch Language (English <-> Tieng Viet)", vi: "Chuyen Ngon Ngu (Tieng Viet <-> English)" },
    MenuItem { key: '0', action: MenuAction::Exit, en: "Exit", vi: "Thoat" },
];

const LAPTOP_MENU: &[MenuItem] = &[
    MenuItem { key: '1', action: MenuAction::FullDeepCheck, en: "Full Device Deep Check — All 7 Parts (~25s Active CPU/RAM/Disk)", vi: "Check Tong The 7 Bo Phan Laptop (~25s Deep Active CPU/RAM/O Cung)" },
    MenuItem { key: '2', action: MenuAction::Cpu, en: "Check CPU Only (Cache, WHEA + Single/Multi & Throttling Test)", vi: "Check Rieng CPU (Cache, WHEA + Test Don/Da Nhan & Tan Nhiet)" },
    MenuItem { key: '3', action: MenuAction::Ram, en: "Check RAM Only (Slots, Channel, XMP, Swap + 4-Pattern & GB/s)", vi: "Check Rieng RAM (Khe, Kenh Doi, XMP, Swap + Test 4-Mau & GB/s)" },
    MenuItem { key: '4', action: MenuAction::Gpu, en: "Check GPU Only (True 64-bit VRAM, Temp, TDR 4101 + WebGL2 Stress)", vi: "Check Rieng GPU (VRAM 64-bit That, Nhiet, Loi TDR 4101 + Stress)" },
    MenuItem { key: '5', action: MenuAction::Storage, en: "Check Storage Only (SMART, Spare, Free %, TRIM + Seq & 4K IOPS)", vi: "Check Rieng O Cung (SMART, Spare, Dung Luong Trong, TRIM + 4K IOPS)" },
    MenuItem { key: '6', action: MenuAction::Battery, en: "Check Battery & Charger Only (Health %, Cycles, Watts)", vi: "Check Rieng Pin Laptop & Cong Suat Sac (%, Chu Ky, Watts)" },
    MenuItem { key: '7', action: MenuAction::NetIo, en: "Check Board/OS, Wi-Fi, Display EDID, Speaker Bass & CMD Keyboard", vi: "Check Main/OS, Wi-Fi, Man Hinh EDID, Loa Am Tram & Ban Phim CMD" },
    MenuItem { key: '8', action: MenuAction::OfflineSuite, en: "Open Offline Suite (Screen/Hz, Keyboard, Cam/Mic, Touchpad, GPU Stress)", vi: "Mo Bo Test Offline (Man/Hz, Phim, Cam/Mic, Touchpad, GPU WebGL2)" },
    MenuItem { key: '9', action: MenuAction::Export, en: "Export Full Health Report to ./reports/ (HTML + JSON + SHA-256)", vi: "Xuat Bao Cao Suc Khoe vao ./reports/ (HTML + JSON + SHA-256)" },
    MenuItem { key: 'p', action: MenuAction::ToggleProfile, en: "Switch Workflow Profile (Laptop <-> Desktop PC)", vi: "Chuyen Che Do (Laptop <-> Desktop PC)" },
    MenuItem { key: 'l', action: MenuAction::ToggleLang, en: "Switch Language (English <-> Tieng Viet)", vi: "Chuyen Ngon Ngu (Tieng Viet <-> English)" },
    MenuItem { key: '0', action: MenuAction::Exit, en: "Exit", vi: "Thoat" },
];

struct RawModeGuard;
impl RawModeGuard { fn enable() -> io::Result<Self> { terminal::enable_raw_mode()?; Ok(Self) } }
impl Drop for RawModeGuard { fn drop(&mut self) { let _ = terminal::disable_raw_mode(); } }

struct AudioTempGuard(PathBuf);
impl Drop for AudioTempGuard { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

fn detect_initial_kind(mode: ProfileMode) -> DeviceKind {
    match mode {
        ProfileMode::Desktop => DeviceKind::Desktop,
        ProfileMode::Laptop => DeviceKind::Laptop,
        ProfileMode::Auto => if platform::sample_battery_quick().0.is_some() { DeviceKind::Laptop } else { DeviceKind::Desktop },
    }
}

/// Runs the complete Deep Active Scan pipeline (~25s): Telemetry -> CPU -> RAM -> Disk.
pub fn run_full_deep_scan(profile: ProfileMode, lang: Lang) -> AuditReport {
    println!("[1/4] {}", lang.tr("Collecting deep hardware telemetry...", "Dang thu thap thong so phan cung sau..."));
    let snap = platform::collect_snapshot();

    println!("[2/4] {}", lang.tr("CPU Single/Multi-Core & Thermal Throttling Test (10s)...", "Test CPU Don/Da Nhan & Giam Xung Nhiet (10s)..."));
    let cpu = benchmarks::run_cpu_bench(8, |el, tot, kops| {
        let filled = ((el as usize) * 20) / (tot.max(1) as usize);
        print!("\r      [{}{}] {el:>2}/{tot}s | {kops:>9.0} kops/s   ", "#".repeat(filled), "-".repeat(20 - filled));
        let _ = io::stdout().flush();
    });
    println!();

    println!("[3/4] {}", lang.tr("RAM 4-Pattern Integrity, Bandwidth & Latency Test (256MB)...", "Test RAM 4-Mau Bit, Bang Thong & Do Tre (256MB)..."));
    let ram = benchmarks::run_ram_bench(256, |stage| println!("      {stage}"));

    println!("[4/4] {}", lang.tr("Storage Sequential MB/s & Random 4K IOPS Test (128MB, auto-delete)...", "Test O Cung Tuan Tu MB/s & Ngau Nhien 4K IOPS (128MB, tu xoa)..."));
    let disk = match benchmarks::run_disk_bench(128) {
        Ok(d) => Some(d),
        Err(e) => { println!("      Warning: {e}"); None }
    };
    println!();
    scoring::evaluate_report(snap, profile, lang, ActiveBenchSuite { cpu: Some(cpu), ram: Some(ram), disk })
}

pub fn run_interactive_menu(initial_profile: ProfileMode, lang: Lang, out_dir: &Path) {
    let mut st = MenuState { profile_mode: initial_profile, active_kind: detect_initial_kind(initial_profile), lang, cached: None, out_dir };
    let mut selected: usize = 0;
    loop {
        let items = match st.active_kind { DeviceKind::Desktop => DESKTOP_MENU, DeviceKind::Laptop => LAPTOP_MENU };
        if selected >= items.len() { selected = 0; }
        if let Err(e) = draw_menu(items, selected, &st) { eprintln!("Menu render error: {e}"); break; }
        let Some(action) = read_menu_choice(items, &mut selected) else { continue };
        if !dispatch_menu_action(&mut st, action) { break; }
    }
}

fn dispatch_menu_action(st: &mut MenuState<'_>, action: MenuAction) -> bool {
    match action {
        MenuAction::Exit => return false,
        MenuAction::ToggleProfile => toggle_profile(st),
        MenuAction::ToggleLang => toggle_lang(st),
        MenuAction::FullDeepCheck => handle_full_deep_check(st),
        MenuAction::Cpu => handle_cpu_check(st),
        MenuAction::Ram => handle_ram_check(st),
        MenuAction::Gpu => handle_gpu_check(st),
        MenuAction::Storage => handle_storage_check(st),
        MenuAction::Battery => handle_simple_component(st, ComponentId::Battery),
        MenuAction::BoardPower => handle_simple_component(st, ComponentId::BoardPowerOs),
        MenuAction::NetIo => handle_net_io_check(st),
        MenuAction::OfflineSuite => handle_offline_suite(st),
        MenuAction::Export => handle_export_reports(st),
    }
    true
}

fn toggle_profile(st: &mut MenuState<'_>) {
    st.active_kind = st.active_kind.toggle();
    st.profile_mode = match st.active_kind { DeviceKind::Desktop => ProfileMode::Desktop, DeviceKind::Laptop => ProfileMode::Laptop };
    if let Some(old) = st.cached.take() {
        st.cached = Some(scoring::evaluate_report(old.snapshot, st.profile_mode, st.lang, old.benchmarks));
    }
}

fn toggle_lang(st: &mut MenuState<'_>) {
    st.lang = st.lang.toggle();
    if let Some(old) = st.cached.take() {
        st.cached = Some(scoring::evaluate_report(old.snapshot, st.profile_mode, st.lang, old.benchmarks));
    }
}

fn handle_full_deep_check(st: &mut MenuState<'_>) {
    clear_screen();
    let rep = run_full_deep_scan(st.profile_mode, st.lang);
    st.active_kind = rep.device_kind;
    views::print_part_by_part_summary(&rep);
    st.cached = Some(rep);
    pause_enter(st.lang);
}

fn handle_simple_component(st: &mut MenuState<'_>, id: ComponentId) {
    let lang = st.lang;
    let rep = ensure_report(st);
    clear_screen();
    views::print_component_detail(rep, id);
    pause_enter(lang);
}

fn handle_cpu_check(st: &mut MenuState<'_>) {
    clear_screen();
    let lang = st.lang;
    {
        let rep = ensure_report(st);
        views::print_component_detail(rep, ComponentId::Cpu);
        views::print_laptop_battery_stress_note(rep);
    }
    println!("\n{}", lang.tr("Run dedicated CPU Test? [1] 10s Quick | [2] 30s Thermal Stress | [0] Back:", "Chay bai test rieng CPU? [1] 10s Nhanh | [2] 30s Stress Nhiet | [0] Quay lai:"));
    let secs = match read_single_char() { '1' => 8, '2' => 28, _ => return };
    let cpu = benchmarks::run_cpu_bench(secs, |el, tot, kops| {
        let filled = ((el as usize) * 24) / (tot.max(1) as usize);
        print!("\r  [{}{}] {el:>2}/{tot}s | {kops:>9.0} kops/s   ", "#".repeat(filled), "-".repeat(24 - filled));
        let _ = io::stdout().flush();
    });
    println!("\n");
    if let Some(mut old) = st.cached.take() {
        old.benchmarks.cpu = Some(cpu);
        let updated = scoring::evaluate_report(old.snapshot, st.profile_mode, lang, old.benchmarks);
        views::print_component_detail(&updated, ComponentId::Cpu);
        views::print_laptop_battery_stress_note(&updated);
        st.cached = Some(updated);
    }
    pause_enter(lang);
}

fn handle_ram_check(st: &mut MenuState<'_>) {
    clear_screen();
    let lang = st.lang;
    views::print_component_detail(ensure_report(st), ComponentId::Ram);
    println!("\n{}", lang.tr("Run dedicated RAM 4-Pattern + Bandwidth/Latency Test? [1] 256MB | [2] 512MB | [0] Back:", "Chay test rieng RAM 4-Mau + Bang Thong/Do Tre? [1] 256MB | [2] 512MB | [0] Quay lai:"));
    let mb = match read_single_char() { '1' => 256, '2' => 512, _ => return };
    let ram = benchmarks::run_ram_bench(mb, |stage| println!("  {stage}"));
    println!();
    if let Some(mut old) = st.cached.take() {
        old.benchmarks.ram = Some(ram);
        let updated = scoring::evaluate_report(old.snapshot, st.profile_mode, lang, old.benchmarks);
        views::print_component_detail(&updated, ComponentId::Ram);
        st.cached = Some(updated);
    }
    pause_enter(lang);
}

fn handle_gpu_check(st: &mut MenuState<'_>) {
    clear_screen();
    let lang = st.lang;
    views::print_component_detail(ensure_report(st), ComponentId::Gpu);
    println!("\n{}", lang.tr("Launch Offline WebGL2 GPU Shader Stress Test in browser? [y/N]: ", "Mo bai test GPU Shader Stress (WebGL2) tren trinh duyet? [y/N]: "));
    if read_yes_no() {
        if let Ok(path) = report::write_offline_hardware_tester(st.active_kind, lang, st.out_dir) {
            let _ = platform::open_in_browser(&path);
            println!("{}", lang.tr("Opened Offline Suite — switch to Tab '5. GPU Stress (WebGL2)'.", "Da mo Bo Test Offline — chon Tab '5. GPU Stress (WebGL2)'."));
        }
        pause_enter(lang);
    }
}

fn handle_storage_check(st: &mut MenuState<'_>) {
    clear_screen();
    let lang = st.lang;
    views::print_component_detail(ensure_report(st), ComponentId::Storage);
    println!("\n{}", lang.tr("Run Storage Sequential MB/s + Random 4K IOPS Benchmark (256MB, auto-delete)? [y/N]: ", "Chay Test Toc Do O Cung (Tuan tu + 4K IOPS, 256MB, tu xoa)? [y/N]: "));
    if !read_yes_no() { return; }
    println!("{}", lang.tr("Running Storage Benchmark...", "Dang chay Benchmark O Cung..."));
    match benchmarks::run_disk_bench(256) {
        Ok(disk) => if let Some(mut old) = st.cached.take() {
            old.benchmarks.disk = Some(disk);
            let updated = scoring::evaluate_report(old.snapshot, st.profile_mode, lang, old.benchmarks);
            views::print_component_detail(&updated, ComponentId::Storage);
            st.cached = Some(updated);
        },
        Err(e) => println!("Error: {e}"),
    }
    pause_enter(lang);
}

fn handle_net_io_check(st: &mut MenuState<'_>) {
    clear_screen();
    let (lang, is_laptop) = (st.lang, st.active_kind == DeviceKind::Laptop);
    {
        let rep = ensure_report(st);
        if is_laptop { views::print_component_detail(rep, ComponentId::BoardPowerOs); println!(); }
        views::print_component_detail(rep, ComponentId::NetworkDisplayIo);
    }
    println!("\n{}", lang.tr("Interactive test: [1] Speaker L/R + Bass Sweep (90-180Hz) | [2] Quick Terminal Keyboard | [0] Back:", "Bai test nhanh: [1] Loa Trai/Phai + Am Tram (90-180Hz) | [2] Ban Phim CMD | [0] Quay lai:"));
    match read_single_char() {
        '1' => { run_audio_rattle_test(lang); pause_enter(lang); }
        '2' => run_cmd_keyboard_test(lang),
        _ => {}
    }
}

fn handle_offline_suite(st: &mut MenuState<'_>) {
    clear_screen();
    match report::write_offline_hardware_tester(st.active_kind, st.lang, st.out_dir) {
        Ok(path) => {
            println!("{}: {}", st.lang.tr("Generated Offline Hardware Suite", "Da tao Bo Test Offline"), path.display());
            if let Err(e) = platform::open_in_browser(&path) { println!("{e}"); }
            else { println!("{}", st.lang.tr("Opened in default web browser.", "Da mo tren trinh duyet mac dinh.")); }
        }
        Err(e) => println!("Error: {e}"),
    }
    pause_enter(st.lang);
}

fn handle_export_reports(st: &mut MenuState<'_>) {
    clear_screen();
    let (lang, out_dir) = (st.lang, st.out_dir);
    let rep = ensure_report(st);
    let (html_path, json_path) = (report::default_report_path(rep, "html", out_dir), report::default_report_path(rep, "json", out_dir));
    match (report::export_html(rep, &html_path), report::export_json(rep, &json_path)) {
        (Ok(()), Ok(())) => {
            println!("{}:\n  HTML: {}\n  JSON: {}\n  SHA-256: {}", lang.tr("Exported reports successfully", "Da xuat bao cao thanh cong"), html_path.display(), json_path.display(), rep.sha256_fingerprint);
            println!("\n{}", lang.tr("Open HTML report now? [Y/n]: ", "Mo bao cao HTML ngay? [Y/n]: "));
            if !read_no_default_yes() { let _ = platform::open_in_browser(&html_path); }
        }
        (Err(e), _) | (_, Err(e)) => println!("Error: {e}"),
    }
    pause_enter(lang);
}

fn ensure_report<'a>(st: &'a mut MenuState<'_>) -> &'a AuditReport {
    if st.cached.is_none() {
        println!("{}", st.lang.tr("Collecting hardware telemetry...", "Dang thu thap thong so phan cung..."));
        let rep = scoring::evaluate_report(platform::collect_snapshot(), st.profile_mode, st.lang, ActiveBenchSuite::default());
        st.active_kind = rep.device_kind;
        st.cached = Some(rep);
    }
    st.cached.as_ref().expect("report initialized")
}

fn draw_menu(items: &[MenuItem], selected: usize, st: &MenuState<'_>) -> io::Result<()> {
    clear_screen();
    let (mut out, lang) = (io::stdout(), st.lang);
    let priv_label = if platform::is_elevated() { "Admin / Root" } else { lang.tr("Standard User (Limited SMART/Logs on Win)", "Standard User (Han che SMART/Logs tren Win)") };
    let mode_tag = if st.profile_mode == ProfileMode::Auto { "Auto" } else { "Manual" };
    execute!(out, SetForegroundColor(Color::Cyan),
        Print("==============================================================================\n"),
        Print(format!("  PC HEALTH CHECK v{} — {}\n", env!("CARGO_PKG_VERSION"), lang.tr("PER-COMPONENT & FULL DEVICE DIAGNOSTICS", "KIEM TRA TUNG BO PHAN & TONG THE THIET BI"))),
        Print("==============================================================================\n"), ResetColor)?;
    println!("  {}: {} ({mode_tag}) | OS: {} ({}) | {}: {}", lang.tr("Workflow", "Che do"), st.active_kind.label(lang), std::env::consts::OS, std::env::consts::ARCH, lang.tr("Lang", "Ngon ngu"), lang.name());
    println!("  {}: {priv_label} | {}: {}", lang.tr("Privilege", "Quyen"), lang.tr("Output", "Thu muc xuat"), st.out_dir.display());
    if let Some(r) = st.cached.as_ref() {
        let mini: String = r.components.iter().take(5).map(|c| format!("{}:{}%", c.name.split_whitespace().next().unwrap_or(&c.name), c.health_pct)).collect::<Vec<_>>().join(" | ");
        execute!(out, Print(format!("  {}: ", lang.tr("Health", "Suc khoe"))), SetForegroundColor(views::health_color(r.health_pct)), Print(format!("{}%", r.health_pct)), ResetColor, Print(format!("  ({mini})\n")))?;
    }
    println!("------------------------------------------------------------------------------");
    for (idx, item) in items.iter().enumerate() {
        let (key_up, label) = (item.key.to_ascii_uppercase(), lang.tr(item.en, item.vi));
        if idx == selected {
            execute!(out, SetForegroundColor(Color::Black), SetBackgroundColor(Color::Cyan), Print(format!(" > [{key_up}] {label} \n")), ResetColor)?;
        } else {
            println!("   [{key_up}] {label}");
        }
    }
    println!("------------------------------------------------------------------------------");
    print!("  {}: ", lang.tr("Use Up/Down + Enter or press [0-9, P, L] (Ctrl+C to exit)", "Dung phim mui ten + Enter hoac bam [0-9, P, L] (Ctrl+C thoat)"));
    out.flush()
}

fn read_menu_choice(items: &[MenuItem], selected: &mut usize) -> Option<MenuAction> {
    let Ok(_guard) = RawModeGuard::enable() else {
        let ch = read_single_char().to_ascii_lowercase();
        return items.iter().find(|i| i.key == ch).map(|i| i.action);
    };
    loop {
        match event::read() {
            Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => match k.code {
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => return Some(MenuAction::Exit),
                KeyCode::Up => { *selected = if *selected == 0 { items.len() - 1 } else { *selected - 1 }; return None; }
                KeyCode::Down => { *selected = (*selected + 1) % items.len(); return None; }
                KeyCode::Enter => return Some(items[*selected].action),
                KeyCode::Esc | KeyCode::Char('q') => return Some(MenuAction::Exit),
                KeyCode::Char(c) => if let Some(found) = items.iter().find(|i| i.key == c.to_ascii_lowercase()) { return Some(found.action); },
                _ => {}
            },
            Ok(_) => {}
            Err(_) => return Some(MenuAction::Exit),
        }
    }
}

fn run_audio_rattle_test(lang: Lang) {
    let stages: &[(&str, f64, f64, Option<f64>, u32)] = &[
        (lang.tr("1/3 Left Channel (440Hz)...", "1/3 Loa TRAI (440Hz)..."), 440.0, 0.0, None, 1100),
        (lang.tr("2/3 Right Channel (554Hz)...", "2/3 Loa PHAI (554Hz)..."), 0.0, 554.0, None, 1100),
        (lang.tr("3/3 Bass Sweep Distortion Test (90Hz -> 180Hz Stereo)...", "3/3 Test Am Tram / Re Loa (90Hz -> 180Hz Stereo)..."), 90.0, 90.0, Some(180.0), 2200),
    ];
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = AudioTempGuard(std::env::temp_dir().join(format!("healthcheck-audio-{}-{nanos}.wav", std::process::id())));
    for (msg, l, r, sweep, ms) in stages {
        println!("  {msg}");
        if let Err(e) = std::fs::write(&tmp.0, platform::build_stereo_wav(*l, *r, *sweep, *ms)) { println!("  Error: {e}"); break; }
        if let Err(e) = platform::play_wav_file(&tmp.0) { println!("  {e}"); break; }
    }
    println!("{}", lang.tr("Audio test complete.", "Hoan tat test loa."));
}

fn run_cmd_keyboard_test(lang: Lang) {
    clear_screen();
    println!("=== {} (< {}ms) ===", lang.tr("QUICK TERMINAL KEYBOARD & CHATTER TEST", "TEST BAN PHIM NHANH TRONG CMD & CHATTER"), Thresholds::KEY_CHATTER_MS);
    println!("{}\n", lang.tr("Press keys to test. Press [ESC] twice (< 1s) or [Ctrl+C] to exit.", "Bam phim de kiem tra. Bam [ESC] 2 lan (< 1s) hoac [Ctrl+C] de thoat."));
    let (mut tested, mut last_press, mut chatter_count, mut last_esc) = (HashSet::new(), HashMap::<KeyCode, Instant>::new(), 0u32, None::<Instant>);
    let Ok(_guard) = RawModeGuard::enable() else { println!("Raw mode unavailable."); return; };
    loop {
        match event::read() {
            Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => {
                if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) { break; }
                if k.code == KeyCode::Esc {
                    if last_esc.is_some_and(|prev| prev.elapsed() < Duration::from_secs(1)) { break; }
                    last_esc = Some(Instant::now());
                } else { last_esc = None; }
                let chatter = last_press.insert(k.code, Instant::now()).is_some_and(|prev| prev.elapsed().as_millis() < Thresholds::KEY_CHATTER_MS);
                if chatter { chatter_count += 1; }
                let name = format!("{:?}", k.code);
                tested.insert(name.clone());
                let (col, warn) = if chatter { (Color::Red, " [!] CHATTER (<35ms)") } else { (Color::Green, "") };
                let _ = execute!(io::stdout(), cursor::MoveToColumn(0), terminal::Clear(ClearType::CurrentLine), SetForegroundColor(col), Print(format!("  {}: {:<14} | {}: {:<3} | Chatter: {}{}   ", lang.tr("Key", "Phim"), name, lang.tr("Tested", "Da test"), tested.len(), chatter_count, warn)), ResetColor);
                let _ = io::stdout().flush();
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    drop(_guard);
    println!("\n{} ({}: {}, Chatter: {}).", lang.tr("Exited keyboard test", "Da thoat test ban phim"), lang.tr("Keys tested", "So phim da test"), tested.len(), chatter_count);
    pause_enter(lang);
}

fn clear_screen() { let _ = execute!(io::stdout(), terminal::Clear(ClearType::All), cursor::MoveTo(0, 0)); }
fn pause_enter(lang: Lang) { print!("\n{}", lang.tr("Press [Enter] to return to Menu...", "Nhan [Enter] de quay lai Menu...")); let _ = io::stdout().flush(); let mut s = String::new(); let _ = io::stdin().read_line(&mut s); }
fn read_single_char() -> char { let mut s = String::new(); let _ = io::stdin().read_line(&mut s); s.trim().chars().next().unwrap_or('0') }
fn read_yes_no() -> bool { matches!(read_single_char().to_ascii_lowercase(), 'y') }
fn read_no_default_yes() -> bool { matches!(read_single_char().to_ascii_lowercase(), 'n') }
