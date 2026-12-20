use crate::models::StorageDisk;
use crate::platform::run_cmd_timeout;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn platform_smartctl_candidates(bin_name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(target_os = "macos") {
        for dir in ["/opt/homebrew/bin", "/opt/homebrew/sbin", "/usr/local/bin", "/usr/local/sbin"] {
            out.push(PathBuf::from(dir).join(bin_name));
        }
        return out;
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(base) = std::env::var_os(var) {
            out.push(PathBuf::from(base).join("smartmontools").join("bin").join(bin_name));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(local).join("Microsoft").join("WinGet").join("Links").join(bin_name));
    }
    out
}

/// Portable smartctl discovery: checks next to executable first, then env-resolved standard locations & PATH.
pub fn find_smartctl() -> Option<PathBuf> {
    let bin_name = if cfg!(target_os = "windows") { "smartctl.exe" } else { "smartctl" };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [dir.join(bin_name), dir.join("bin").join(bin_name)] {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    if let Some(found) = platform_smartctl_candidates(bin_name).into_iter().find(|p| p.is_file()) {
        return Some(found);
    }

    if run_cmd_timeout(bin_name, &["--version"], Duration::from_secs(2)).ok {
        return Some(PathBuf::from(bin_name));
    }
    None
}

/// Parses `smartctl -a -j <device>` JSON output into a `StorageDisk` (Windows & macOS).
pub fn parse_smartctl_json(raw: &str) -> Option<StorageDisk> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    let model = v
        .get("model_name")
        .and_then(|x| x.as_str())
        .unwrap_or("Unknown Disk")
        .trim()
        .to_string();

    let protocol = v
        .get("device")
        .and_then(|d| d.get("protocol"))
        .and_then(|x| x.as_str())
        .unwrap_or("Unknown")
        .to_string();

    let size_bytes = v
        .get("user_capacity")
        .and_then(|u| u.get("bytes"))
        .and_then(|b| b.as_u64())
        .unwrap_or(0);
    let size_gb = (size_bytes as f64) / 1_000_000_000.0;

    let smart_status = match v
        .get("smart_status")
        .and_then(|s| s.get("passed"))
        .and_then(|p| p.as_bool())
    {
        Some(true) => "Healthy (Verified)".to_string(),
        Some(false) => "FAILING".to_string(),
        None => "Unknown".to_string(),
    };

    let nvme = v.get("nvme_smart_health_information_log");
    let wear_pct = nvme
        .and_then(|n| n.get("percentage_used"))
        .and_then(|x| x.as_u64())
        .map(|x| x.min(100) as u8);
    let available_spare_pct = nvme
        .and_then(|n| n.get("available_spare"))
        .and_then(|x| x.as_u64())
        .map(|x| x.min(100) as u8);

    let temperature_c = v
        .get("temperature")
        .and_then(|t| t.get("current"))
        .and_then(|x| x.as_i64())
        .or_else(|| nvme.and_then(|n| n.get("temperature")).and_then(|x| x.as_i64()))
        .map(|x| x as i32);

    let power_on_hours = v
        .get("power_on_time")
        .and_then(|t| t.get("hours"))
        .and_then(|x| x.as_u64())
        .or_else(|| {
            nvme.and_then(|n| n.get("power_on_hours"))
                .and_then(|x| x.as_u64())
        });

    let tbw_tb = nvme
        .and_then(|n| n.get("data_units_written"))
        .and_then(|x| x.as_u64())
        .map(|units| ((units as f64) * 512_000.0) / 1_000_000_000_000.0);

    let media_errors = nvme
        .and_then(|n| n.get("media_errors"))
        .and_then(|x| x.as_u64());
    let unsafe_shutdowns = nvme
        .and_then(|n| n.get("unsafe_shutdowns"))
        .and_then(|x| x.as_u64());

    let media_type = if protocol.eq_ignore_ascii_case("NVMe") {
        "SSD (NVMe)".to_string()
    } else if v.get("rotation_rate").and_then(|x| x.as_u64()) == Some(0) {
        "SSD".to_string()
    } else if v.get("rotation_rate").and_then(|x| x.as_u64()).unwrap_or(0) > 0 {
        "HDD".to_string()
    } else {
        "Unknown".to_string()
    };

    Some(StorageDisk {
        model,
        bus_type: protocol,
        media_type,
        size_gb,
        smart_status,
        wear_pct,
        available_spare_pct,
        temperature_c,
        power_on_hours,
        tbw_tb,
        read_errors: None,
        write_errors: None,
        media_errors,
        unsafe_shutdowns,
        source: "smartctl".to_string(),
    })
}

/// Scans disks with portable `smartctl` if present.
pub fn query_smartctl_disks(smartctl: &Path) -> Vec<StorageDisk> {
    let exe = smartctl.to_string_lossy();
    let scan = run_cmd_timeout(&exe, &["--scan", "-j"], Duration::from_secs(4));
    let mut devices: Vec<String> = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&scan.stdout) {
        if let Some(arr) = v.get("devices").and_then(|d| d.as_array()) {
            for item in arr {
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    devices.push(name.to_string());
                }
            }
        }
    }
    if devices.is_empty() && cfg!(target_os = "macos") {
        devices.push("disk0".to_string());
    }

    devices
        .iter()
        .filter_map(|dev| {
            let out = run_cmd_timeout(&exe, &["-a", "-j", dev], Duration::from_secs(4));
            parse_smartctl_json(&out.stdout)
        })
        .collect()
}

/// Canonical smartctl merger (prevents empty-model match & duplicate-model overwrite).
pub fn merge_smartctl_disks(base: &mut Vec<StorageDisk>, smart_disks: Vec<StorageDisk>) {
    let mut matched = HashSet::new();
    for sd in smart_disks {
        let sk = sd.model.trim().to_ascii_lowercase();
        let target_idx = if !sk.is_empty() && sk != "unknown disk" {
            base.iter().enumerate().position(|(i, d)| {
                if matched.contains(&i) {
                    return false;
                }
                let dk = d.model.trim().to_ascii_lowercase();
                !dk.is_empty() && (dk == sk || dk.contains(&sk) || sk.contains(&dk))
            })
        } else {
            None
        };

        if let Some(idx) = target_idx {
            matched.insert(idx);
            let d = &mut base[idx];
            if sd.smart_status != "Unknown" {
                d.smart_status = sd.smart_status;
            }
            d.wear_pct = sd.wear_pct.or(d.wear_pct);
            d.available_spare_pct = sd.available_spare_pct.or(d.available_spare_pct);
            d.temperature_c = sd.temperature_c.or(d.temperature_c);
            d.power_on_hours = sd.power_on_hours.or(d.power_on_hours);
            d.tbw_tb = sd.tbw_tb.or(d.tbw_tb);
            d.media_errors = sd.media_errors.or(d.media_errors);
            d.unsafe_shutdowns = sd.unsafe_shutdowns.or(d.unsafe_shutdowns);
            if !d.source.contains("smartctl") {
                d.source = format!("{}+smartctl", d.source);
            }
        } else {
            base.push(sd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{merge_smartctl_disks, parse_smartctl_json};
    use crate::models::StorageDisk;

    #[test]
    fn parses_apple_silicon_smartctl_json() {
        let fixture = r#"{
            "model_name": "APPLE SSD AP0512Q",
            "device": { "protocol": "NVMe" },
            "user_capacity": { "bytes": 500277792768 },
            "smart_status": { "passed": true },
            "temperature": { "current": 34 },
            "power_on_time": { "hours": 412 },
            "nvme_smart_health_information_log": {
                "percentage_used": 3,
                "available_spare": 100,
                "data_units_written": 25000000,
                "media_errors": 0,
                "unsafe_shutdowns": 12
            }
        }"#;
        let disk = parse_smartctl_json(fixture).expect("should parse smartctl");
        assert_eq!(disk.model, "APPLE SSD AP0512Q");
        assert_eq!(disk.wear_pct, Some(3));
        assert_eq!(disk.available_spare_pct, Some(100));
        assert_eq!(disk.power_on_hours, Some(412));
        assert_eq!(disk.media_errors, Some(0));
        assert!((disk.tbw_tb.unwrap() - 12.8).abs() < 0.1);
    }

    #[test]
    fn merge_handles_identical_models_and_preserves_existing_fields() {
        let mut base = vec![
            StorageDisk {
                model: "Samsung 980 PRO".into(),
                temperature_c: Some(40),
                source: "CIM".into(),
                ..Default::default()
            },
            StorageDisk {
                model: "Samsung 980 PRO".into(),
                temperature_c: Some(42),
                source: "CIM".into(),
                ..Default::default()
            },
        ];
        let sd1 = StorageDisk {
            model: "Samsung 980 PRO".into(),
            wear_pct: Some(5),
            available_spare_pct: Some(98),
            power_on_hours: Some(100),
            smart_status: "Healthy (Verified)".into(),
            source: "smartctl".into(),
            ..Default::default()
        };
        let sd2 = StorageDisk {
            model: "Samsung 980 PRO".into(),
            wear_pct: Some(12),
            power_on_hours: Some(900),
            smart_status: "Healthy (Verified)".into(),
            source: "smartctl".into(),
            ..Default::default()
        };
        merge_smartctl_disks(&mut base, vec![sd1, sd2]);
        assert_eq!(base.len(), 2);
        assert_eq!(base[0].power_on_hours, Some(100));
        assert_eq!(base[0].available_spare_pct, Some(98));
        assert_eq!(base[0].temperature_c, Some(40));
        assert_eq!(base[1].power_on_hours, Some(900));
        assert_eq!(base[1].temperature_c, Some(42));
    }
}
