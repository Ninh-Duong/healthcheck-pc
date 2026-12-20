pub mod macos;
pub mod smartctl;
pub mod windows;

use crate::models::RawSystemSnapshot;
use std::f64::consts::PI;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct CmdResult {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Runs an external command with a hard timeout; detaches reader threads on timeout so grandchildren never deadlock.
pub fn run_cmd_timeout(program: &str, args: &[&str], timeout: Duration) -> CmdResult {
    run_cmd_timeout_env(program, args, &[], timeout)
}

pub fn run_cmd_timeout_env(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    timeout: Duration,
) -> CmdResult {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in envs {
        cmd.env(k, v);
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CmdResult {
                ok: false,
                stdout: String::new(),
                stderr: format!("spawn failed: {e}"),
                timed_out: false,
            };
        }
    };

    let pid = child.id();
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();

    let out_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = out_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });
    let err_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = err_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        String::from_utf8_lossy(&buf).into_owned()
    });

    // ponytail: 25ms poll loop avoids async runtime; fine for 1-12s OS probes.
    let start = Instant::now();
    let mut timed_out = false;
    let mut ok = false;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ok = status.success();
                break;
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    timed_out = true;
                    kill_process_tree(pid, &mut child);
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                break;
            }
        }
    }

    if timed_out {
        // Detach reader threads so leaked grandchild pipe handles cannot block past timeout.
        return CmdResult {
            ok: false,
            stdout: String::new(),
            stderr: "command timed out".to_string(),
            timed_out: true,
        };
    }

    CmdResult {
        ok,
        stdout: out_handle.join().unwrap_or_default(),
        stderr: err_handle.join().unwrap_or_default(),
        timed_out: false,
    }
}

fn kill_process_tree(pid: u32, child: &mut std::process::Child) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = pid;
    let _ = child.kill();
    let _ = child.wait();
}

/// Converts UNIX timestamp seconds into UTC ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`) via Howard Hinnant's algorithm.
pub fn current_utc_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

pub fn collect_snapshot() -> RawSystemSnapshot {
    #[cfg(target_os = "windows")]
    {
        windows::collect()
    }
    #[cfg(target_os = "macos")]
    {
        macos::collect()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let mut snap = RawSystemSnapshot::default();
        snap.collected_at_utc = current_utc_iso8601();
        snap.os_family = std::env::consts::OS.to_string();
        snap.notes
            .push("Unsupported OS: deep diagnostics supported on Windows and macOS.".to_string());
        snap
    }
}

pub fn sample_battery_quick() -> (Option<u8>, Option<u32>, Option<bool>) {
    #[cfg(target_os = "windows")]
    {
        windows::sample_battery_quick()
    }
    #[cfg(target_os = "macos")]
    {
        macos::sample_battery_quick()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        (None, None, None)
    }
}

/// Memoized elevation check (process privileges cannot change mid-run).
pub fn is_elevated() -> bool {
    static CACHED: OnceLock<bool> = OnceLock::new();
    *CACHED.get_or_init(|| {
        #[cfg(target_os = "windows")]
        {
            windows::is_admin()
        }
        #[cfg(target_os = "macos")]
        {
            run_cmd_timeout("id", &["-u"], Duration::from_secs(2))
                .stdout
                .trim()
                == "0"
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            false
        }
    })
}

/// Opens a local file in the OS default browser without shell interpretation (no cmd.exe injection).
pub fn open_in_browser(path: &Path) -> Result<(), String> {
    let target = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open browser: {e}"))
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["--", &target])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open browser: {e}"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = target;
        Err("Browser launch unsupported on this OS".to_string())
    }
}

/// Plays a local WAV file via native OS tools, passing path via env var on Windows (zero quoting surface).
pub fn play_wav_file(path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        let res = run_cmd_timeout_env(
            "powershell",
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(New-Object Media.SoundPlayer $env:HC_WAV_PATH).PlaySync()",
            ],
            &[("HC_WAV_PATH", &p)],
            Duration::from_secs(8),
        );
        if res.ok {
            Ok(())
        } else {
            Err(format!("Audio playback error: {}", res.stderr.trim()))
        }
    }
    #[cfg(target_os = "macos")]
    {
        let res = run_cmd_timeout("afplay", &["--", &p], Duration::from_secs(8));
        if res.ok {
            Ok(())
        } else {
            Err(format!("Audio playback error: {}", res.stderr.trim()))
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = p;
        Err("WAV playback unsupported on this OS".to_string())
    }
}

/// Generates a 16-bit PCM stereo WAV buffer (pure Rust, exact linear chirp phase integral).
pub fn build_stereo_wav(
    left_hz: f64,
    right_hz: f64,
    sweep_end_hz: Option<f64>,
    duration_ms: u32,
) -> Vec<u8> {
    let sample_rate: u32 = 44_100;
    let num_samples = (sample_rate as u64 * duration_ms as u64 / 1000) as usize;
    let data_bytes = (num_samples * 4) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let amp = 0.45 * (i16::MAX as f64);
    for i in 0..num_samples {
        let t = i as f64 / sample_rate as f64;
        let frac = i as f64 / num_samples.max(1) as f64;
        let sample = |base_hz: f64| -> i16 {
            if base_hz <= 0.0 {
                return 0;
            }
            let eff = sweep_end_hz
                .map(|end| base_hz + (end - base_hz) * frac * 0.5)
                .unwrap_or(base_hz);
            ((2.0 * PI * eff * t).sin() * amp) as i16
        };
        wav.extend_from_slice(&sample(left_hz).to_le_bytes());
        wav.extend_from_slice(&sample(right_hz).to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::{build_stereo_wav, format_unix_utc};

    #[test]
    fn formats_unix_epoch_and_modern_date() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_735_689_600), "2025-01-01T00:00:00Z");
    }

    #[test]
    fn generates_valid_stereo_wav_header() {
        let wav = build_stereo_wav(440.0, 0.0, None, 100);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + 4410 * 4);
    }
}
