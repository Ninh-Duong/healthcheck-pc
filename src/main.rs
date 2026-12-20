mod benchmarks;
mod bootstrap;
mod models;
mod platform;
mod report;
mod scoring;
mod sha256;
mod ui;
mod views;

use models::{ActiveBenchSuite, ComponentId, Lang, ProfileMode};
use std::env;
use std::path::{Path, PathBuf};
use std::process;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckTarget {
    AllDeep,
    Part(ComponentId),
}

#[derive(Debug, PartialEq, Eq)]
struct CliOpts {
    help: bool,
    quick: bool,
    no_elevate: bool,
    skip_setup: bool,
    lang: Lang,
    profile: ProfileMode,
    check: Option<CheckTarget>,
    export_fmt: Option<String>,
    out_dir: Option<PathBuf>,
}

fn parse_check_target(val: &str) -> Result<CheckTarget, String> {
    match val {
        "all" => Ok(CheckTarget::AllDeep),
        "cpu" => Ok(CheckTarget::Part(ComponentId::Cpu)),
        "ram" | "mem" => Ok(CheckTarget::Part(ComponentId::Ram)),
        "gpu" => Ok(CheckTarget::Part(ComponentId::Gpu)),
        "disk" | "storage" | "ssd" => Ok(CheckTarget::Part(ComponentId::Storage)),
        "battery" | "bat" => Ok(CheckTarget::Part(ComponentId::Battery)),
        "board" | "os" | "power" => Ok(CheckTarget::Part(ComponentId::BoardPowerOs)),
        "net" | "network" | "io" => Ok(CheckTarget::Part(ComponentId::NetworkDisplayIo)),
        _ => Err(format!("Invalid --check '{val}' (expected: all, cpu, ram, gpu, disk, battery, board, net)")),
    }
}

fn next_arg<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i).map(String::as_str).ok_or_else(|| format!("Missing value for {flag}"))
}

fn parse_args(args: &[String]) -> Result<CliOpts, String> {
    let mut opts = CliOpts {
        help: false, quick: false, no_elevate: false, skip_setup: false,
        lang: Lang::En, profile: ProfileMode::Auto, check: None, export_fmt: None, out_dir: None,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => opts.help = true,
            "--quick" => opts.quick = true,
            "--no-elevate" => opts.no_elevate = true,
            "--skip-setup" => opts.skip_setup = true,
            "--lang" => opts.lang = match next_arg(args, &mut i, "--lang")?.to_ascii_lowercase().as_str() {
                "en" => Lang::En, "vi" => Lang::Vi,
                v => return Err(format!("Invalid --lang '{v}' (expected: en or vi)")),
            },
            "--profile" => opts.profile = match next_arg(args, &mut i, "--profile")?.to_ascii_lowercase().as_str() {
                "auto" => ProfileMode::Auto, "desktop" | "pc" => ProfileMode::Desktop, "laptop" => ProfileMode::Laptop,
                v => return Err(format!("Invalid --profile '{v}' (expected: auto, desktop, or laptop)")),
            },
            "--check" => opts.check = Some(parse_check_target(&next_arg(args, &mut i, "--check")?.to_ascii_lowercase())?),
            "--export" => {
                let fmt = next_arg(args, &mut i, "--export")?.to_ascii_lowercase();
                if !matches!(fmt.as_str(), "html" | "json" | "both") {
                    return Err(format!("Invalid --export '{fmt}' (expected: html, json, or both)"));
                }
                opts.export_fmt = Some(fmt);
            }
            "--out-dir" => opts.out_dir = Some(PathBuf::from(next_arg(args, &mut i, "--out-dir")?)),
            other => return Err(format!("Unknown argument: '{other}' (use --help for usage)")),
        }
        i += 1;
    }
    Ok(opts)
}

fn export_if_requested(rep: &models::AuditReport, fmt: Option<&str>, out_dir: &Path, lang: Lang) {
    let Some(fmt) = fmt else { return };
    if matches!(fmt, "html" | "both") {
        let path = report::default_report_path(rep, "html", out_dir);
        if let Err(e) = report::export_html(rep, &path) { eprintln!("HTML export error: {e}"); process::exit(2); }
        println!("\n{}: {}", lang.tr("Exported HTML", "Da xuat HTML"), path.display());
    }
    if matches!(fmt, "json" | "both") {
        let path = report::default_report_path(rep, "json", out_dir);
        if let Err(e) = report::export_json(rep, &path) { eprintln!("JSON export error: {e}"); process::exit(2); }
        println!("{}: {}", lang.tr("Exported JSON", "Da xuat JSON"), path.display());
    }
}

fn run_cli_check(target: CheckTarget, opts: &CliOpts, out_dir: &Path) {
    let rep = match target {
        CheckTarget::AllDeep => {
            let r = ui::run_full_deep_scan(opts.profile, opts.lang);
            views::print_part_by_part_summary(&r);
            r
        }
        CheckTarget::Part(part) => {
            let snap = platform::collect_snapshot();
            let mut bench = ActiveBenchSuite::default();
            if !opts.quick {
                match part {
                    ComponentId::Cpu => bench.cpu = Some(benchmarks::run_cpu_bench(5, |_, _, _| {})),
                    ComponentId::Ram => bench.ram = Some(benchmarks::run_ram_bench(128, |_| {})),
                    ComponentId::Storage => bench.disk = benchmarks::run_disk_bench(64).ok(),
                    _ => {}
                }
            }
            let r = scoring::evaluate_report(snap, opts.profile, opts.lang, bench);
            views::print_component_detail(&r, part);
            r
        }
    };
    export_if_requested(&rep, opts.export_fmt.as_deref(), out_dir, opts.lang);
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(msg) => { eprintln!("Argument error: {msg}"); process::exit(1); }
    };
    if opts.help { print_help(opts.lang); return; }

    #[cfg(target_os = "windows")]
    if !opts.no_elevate && !platform::is_elevated() {
        println!("{}", opts.lang.tr("Requesting Administrator privileges (UAC) for full S.M.A.R.T and Event Log access...", "Dang yeu cau quyen Administrator (UAC) de doc S.M.A.R.T va Event Log day du..."));
        let mut forward = args.clone();
        forward.push("--no-elevate".to_string());
        if platform::windows::try_elevate_uac(&forward) { return; }
        println!("{}\n", opts.lang.tr("[!] UAC declined — continuing in Standard User mode.", "[!] Da bo qua UAC — tiep tuc chay che do Standard User."));
    }

    let out_dir = report::resolve_output_dir(opts.out_dir.as_deref());
    if let Some(target) = opts.check {
        run_cli_check(target, &opts, &out_dir);
        return;
    }
    if opts.quick || opts.export_fmt.is_some() {
        let rep = scoring::evaluate_report(platform::collect_snapshot(), opts.profile, opts.lang, ActiveBenchSuite::default());
        views::print_part_by_part_summary(&rep);
        export_if_requested(&rep, opts.export_fmt.as_deref(), &out_dir, opts.lang);
        return;
    }

    if !opts.skip_setup {
        bootstrap::run_startup_loading_screen(&out_dir, opts.lang);
    }
    if std::panic::catch_unwind(|| ui::run_interactive_menu(opts.profile, opts.lang, &out_dir)).is_err() {
        let _ = crossterm::terminal::disable_raw_mode();
        eprintln!("\n[!] Unexpected error occurred. Press [Enter] to exit...");
        let mut s = String::new();
        let _ = std::io::stdin().read_line(&mut s);
        process::exit(1);
    }
}

fn print_help(lang: Lang) {
    println!("healthcheck-pc v{} — {}", env!("CARGO_PKG_VERSION"), lang.tr("Per-Component & Full Device Health Check (Windows & macOS)", "Cong cu Kiem Tra Suc Khoe Tung Bo Phan & Tong The (Windows & macOS)"));
    println!();
    println!("{}:", lang.tr("USAGE", "SU DUNG"));
    println!("  HealthCheck-PC                                  {}", lang.tr("Startup loading screen + interactive menu (English default)", "Man hinh loading + Menu tuong tac trong CMD/Terminal"));
    println!("  HealthCheck-PC --check all                      {}", lang.tr("Run full part-by-part Deep Active Scan (~25s)", "Quet sau tong the tung bo phan (~25s)"));
    println!("  HealthCheck-PC --check cpu|ram|gpu|disk|battery {}", lang.tr("Deep check a single component (+ active benchmark)", "Kiem tra chuyen sau rieng 1 bo phan"));
    println!("  HealthCheck-PC --quick                          {}", lang.tr("Fast telemetry-only scan (~2s, no active benchmarks)", "Quet nhanh chi so (~2s, khong chay benchmark)"));
    println!("  HealthCheck-PC --lang en|vi                     {}", lang.tr("Select language (default: en)", "Chon ngon ngu (mac dinh: en)"));
    println!("  HealthCheck-PC --profile auto|desktop|laptop    {}", lang.tr("Select Desktop PC or Laptop workflow", "Chon che do Desktop hoac Laptop"));
    println!("  HealthCheck-PC --export html|json|both          {}", lang.tr("Export report(s) into ./reports/ with SHA-256", "Xuat bao cao vao ./reports/ kem SHA-256"));
    println!("  HealthCheck-PC --out-dir <DIR>                  {}", lang.tr("Override output folder (default: ./reports)", "Doi thu muc xuat bao cao (mac dinh: ./reports)"));
    println!("  HealthCheck-PC --skip-setup                     {}", lang.tr("Skip interactive startup loading/dependency check", "Bo qua man hinh loading kiem tra goi khi khoi dong"));
    println!("  HealthCheck-PC --no-elevate                     {}", lang.tr("Skip automatic Windows UAC elevation prompt", "Bo qua hop thoai xin quyen UAC tren Windows"));
}

#[cfg(test)]
mod tests {
    use super::{parse_args, CheckTarget};
    use crate::models::{ComponentId, Lang, ProfileMode};
    use std::path::PathBuf;

    #[test]
    fn parses_per_component_out_dir_and_default_cli_options() {
        let def = parse_args(&[]).unwrap();
        assert_eq!((def.lang, def.profile, def.check, def.skip_setup, def.out_dir), (Lang::En, ProfileMode::Auto, None, false, None));
        let cpu = parse_args(&["--check".into(), "cpu".into(), "--lang".into(), "vi".into(), "--skip-setup".into()]).unwrap();
        assert_eq!((cpu.check, cpu.lang, cpu.skip_setup), (Some(CheckTarget::Part(ComponentId::Cpu)), Lang::Vi, true));
        let all = parse_args(&["--check".into(), "all".into(), "--export".into(), "both".into(), "--out-dir".into(), "my-reports".into()]).unwrap();
        assert_eq!((all.check, all.export_fmt.as_deref(), all.out_dir), (Some(CheckTarget::AllDeep), Some("both"), Some(PathBuf::from("my-reports"))));
        assert!(parse_args(&["--check".into(), "invalid".into()]).is_err());
    }
}
