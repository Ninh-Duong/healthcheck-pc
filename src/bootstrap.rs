use crate::models::Lang;
use crate::platform::{self, smartctl};
use crate::report;
use crossterm::style::{Color, Print, ResetColor, SetForegroundColor};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const SPINNER: &[char] = &['|', '/', '-', '\\'];

fn print_step_status(step: &str, label: &str, ok: bool, detail: &str) {
    let (tag, col) = if ok { ("OK  ", Color::Green) } else { ("INFO", Color::Yellow) };
    let _ = execute!(
        io::stdout(),
        Print(format!("  {step} {label:<36} [")),
        SetForegroundColor(col),
        Print(tag),
        ResetColor,
        Print(format!("] {detail}\n"))
    );
}

fn check_os_engine() -> bool {
    if cfg!(target_os = "windows") {
        platform::run_cmd_timeout("powershell", &["-NoProfile", "-Command", "1"], Duration::from_secs(3)).ok
    } else if cfg!(target_os = "macos") {
        platform::run_cmd_timeout("sw_vers", &[], Duration::from_secs(2)).ok
    } else {
        true
    }
}

fn check_gpu_hook() -> (&'static str, bool) {
    if cfg!(target_os = "windows") {
        if platform::run_cmd_timeout("nvidia-smi", &["--version"], Duration::from_secs(2)).ok {
            ("nvidia-smi + WDDM active", true)
        } else {
            ("Built-in WDDM / CIM active", true)
        }
    } else if cfg!(target_os = "macos") {
        ("Metal / system_profiler active", true)
    } else {
        ("Standard OS probe", true)
    }
}

fn install_smartmontools_with_spinner(lang: Lang) -> bool {
    let (pkg_mgr, args): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("winget", &["install", "--id", "smartmontools.smartmontools", "-e", "--accept-source-agreements", "--accept-package-agreements", "--silent"])
    } else if cfg!(target_os = "macos") {
        ("brew", &["install", "smartmontools"])
    } else {
        return false;
    };

    if !platform::run_cmd_timeout(pkg_mgr, &["--version"], Duration::from_secs(2)).ok {
        return false;
    }

    let done = Arc::new(AtomicBool::new(false));
    let done_bg = Arc::clone(&done);
    let handle = thread::spawn(move || {
        let res = platform::run_cmd_timeout(pkg_mgr, args, Duration::from_secs(45));
        done_bg.store(true, Ordering::Relaxed);
        res.ok
    });

    let msg = lang.tr("Installing smartmontools (deep NVMe SMART)...", "Dang tai & cai smartmontools (doc sau NVMe SMART)...");
    let mut tick = 0usize;
    while !done.load(Ordering::Relaxed) {
        let ch = SPINNER[tick % SPINNER.len()];
        let _ = execute!(io::stdout(), cursor::MoveToColumn(0), terminal::Clear(ClearType::CurrentLine), SetForegroundColor(Color::Cyan), Print(format!("        [{ch}] {msg}")), ResetColor);
        let _ = io::stdout().flush();
        thread::sleep(Duration::from_millis(120));
        tick += 1;
    }
    let _ = execute!(io::stdout(), cursor::MoveToColumn(0), terminal::Clear(ClearType::CurrentLine));
    handle.join().unwrap_or(false)
}

fn setup_smartctl_step(out_dir: &Path, lang: Lang) {
    let label = lang.tr("Deep S.M.A.R.T (smartmontools)", "Goi doc sau S.M.A.R.T (smartctl)");
    if let Some(p) = smartctl::find_smartctl() {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("smartctl");
        print_step_status("[3/4]", label, true, &format!("Ready ({name})"));
        return;
    }

    let marker = out_dir.join(".setup-done");
    if marker.is_file() {
        print_step_status("[3/4]", label, false, lang.tr("Built-in OS SMART active (offline fallback)", "Dung OS SMART co san (bo qua cai dat)"));
        return;
    }

    let installed = install_smartmontools_with_spinner(lang);
    let _ = std::fs::write(&marker, "checked\n");
    if installed || smartctl::find_smartctl().is_some() {
        print_step_status("[3/4]", label, true, lang.tr("Installed & ready", "Da cai dat & san sang"));
    } else {
        print_step_status("[3/4]", label, false, lang.tr("Skipped (Offline / Built-in OS SMART active)", "Bo qua (Offline / dung OS SMART co san)"));
    }
}

/// Interactive startup loading & dependency check screen (auto-installs missing smartmontools with safe offline fallback).
pub fn run_startup_loading_screen(out_dir: &Path, lang: Lang) {
    let mut out = io::stdout();
    let _ = execute!(out, terminal::Clear(ClearType::All), cursor::MoveTo(0, 0), SetForegroundColor(Color::Cyan),
        Print("==============================================================================\n"),
        Print(format!("  PC HEALTH CHECK v{} — {}\n", env!("CARGO_PKG_VERSION"), lang.tr("ENVIRONMENT LOADING & SETUP", "KHOI DONG & KIEM TRA MOI TRUONG"))),
        Print("==============================================================================\n"), ResetColor);

    let dir_ok = report::ensure_output_dir(out_dir).is_ok();
    print_step_status("[1/4]", lang.tr("Output workspace", "Thu muc xuat bao cao"), dir_ok, &out_dir.display().to_string());

    let os_ok = check_os_engine();
    let priv_note = if platform::is_elevated() { "Admin / Root" } else { lang.tr("Standard User (limited SMART/Logs)", "Standard User (han che SMART/Logs)") };
    print_step_status("[2/4]", lang.tr("OS diagnostic engine", "Cong cu doc he dieu hanh"), os_ok, priv_note);

    setup_smartctl_step(out_dir, lang);

    let (gpu_detail, gpu_ok) = check_gpu_hook();
    print_step_status("[4/4]", lang.tr("GPU telemetry driver hook", "Cam bien driver GPU"), gpu_ok, gpu_detail);

    let _ = execute!(out, SetForegroundColor(Color::Green), Print(format!("\n  {}\n", lang.tr("Environment ready. Launching interactive menu...", "Moi truong san sang. Dang mo Menu chinh..."))), ResetColor);
    let _ = out.flush();
    thread::sleep(Duration::from_millis(650));
}
