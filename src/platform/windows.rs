#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::models::{BatteryForensics, DisplayPanel, GpuInfo, MemorySummary, PeripheralForensics, ProblemDevice, RamStick, RawSystemSnapshot, SecurityForensics, SpecsForensics, StabilityForensics, StorageDisk, VolumeInfo};
use crate::platform::smartctl::{find_smartctl, merge_smartctl_disks, query_smartctl_disks};
use crate::platform::{current_utc_iso8601, run_cmd_timeout, run_cmd_timeout_env};
use serde_json::Value;
use std::time::Duration;

/// Checks if the current Windows process has High Mandatory Level (works even if LanmanServer is stopped).
pub fn is_admin() -> bool {
    cfg!(target_os = "windows") && { let r = run_cmd_timeout("whoami", &["/groups"], Duration::from_secs(2)); r.ok && r.stdout.contains("S-1-16-12288") }
}

/// Attempts to relaunch the current executable with UAC elevation (`-Verb RunAs`) using env vars (zero quoting risk).
pub fn try_elevate_uac(extra_args: &[String]) -> bool {
    if !cfg!(target_os = "windows") { return false; }
    let Ok(exe) = std::env::current_exe() else { return false };
    let (exe_str, args_json) = (exe.to_string_lossy().into_owned(), serde_json::to_string(extra_args).unwrap_or_else(|_| "[]".into()));
    const PS: &str = "try{$a=@(ConvertFrom-Json $env:HC_ELEV_ARGS);if($a.Count -gt 0){Start-Process -FilePath $env:HC_EXE_PATH -ArgumentList $a -Verb RunAs -EA Stop}else{Start-Process -FilePath $env:HC_EXE_PATH -Verb RunAs -EA Stop}}catch{exit 1}";
    run_cmd_timeout_env("powershell", &["-NoProfile", "-NonInteractive", "-Command", PS], &[("HC_EXE_PATH", &exe_str), ("HC_ELEV_ARGS", &args_json)], Duration::from_secs(45)).ok
}

/// Fast single PowerShell/CIM battery probe: `(charge_pct, voltage_mv, is_charging)`.
pub fn sample_battery_quick() -> (Option<u8>, Option<u32>, Option<bool>) {
    if !cfg!(target_os = "windows") { return (None, None, None); }
    const PS: &str = r#"$b=Get-CimInstance Win32_Battery -EA 0|Select -First 1;$s=Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus -EA 0|Select -First 1;@{p=$b.EstimatedChargeRemaining;v=if($s.Voltage){$s.Voltage}else{$b.DesignVoltage};c=$s.Charging;sc=$b.BatteryStatus}|ConvertTo-Json -Compress"#;
    let res = run_cmd_timeout("powershell", &["-NoProfile", "-NonInteractive", "-Command", PS], Duration::from_secs(3));
    let Ok(v) = serde_json::from_str::<Value>(res.stdout.trim()) else { return (None, None, None) };
    (u64_at(&v, "p").map(|x| x.min(100) as u8), u64_at(&v, "v").filter(|&x| x > 0).map(|x| x as u32), v.get("c").and_then(Value::as_bool).or_else(|| u64_at(&v, "sc").map(|c| matches!(c, 2 | 6 | 7 | 8 | 9))))
}

/// Collects a full Windows forensics snapshot via one batched PowerShell script (+ optional nvidia-smi & smartctl).
pub fn collect() -> RawSystemSnapshot {
    let admin = is_admin();
    let res = run_cmd_timeout("powershell", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", PS_COLLECT_SCRIPT], Duration::from_secs(12));
    let mut snap = parse_windows_json(&res.stdout, admin);
    if res.timed_out { snap.notes.push("PowerShell probe timed out (12s) — some telemetry fields may be missing.".into()); }
    else if !res.ok && snap.specs.os_name.is_empty() { snap.notes.push(format!("PowerShell probe error: {}", res.stderr.trim())); }
    if !snap.specs.gpus.is_empty() {
        let nv = run_cmd_timeout("nvidia-smi", &["--query-gpu=name,memory.total,temperature.gpu,utilization.gpu,power.draw,pcie.link.gen.current,pcie.link.width.current", "--format=csv,noheader,nounits"], Duration::from_secs(2));
        if nv.ok && !nv.stdout.trim().is_empty() { apply_nvidia_smi_csv(&nv.stdout, &mut snap.specs.gpus); }
    }
    if let Some(sc_path) = find_smartctl() { snap.smartctl_available = true; merge_smartctl_disks(&mut snap.disks, query_smartctl_disks(&sc_path)); }
    snap
}

const PS_COLLECT_SCRIPT: &str = r#"
[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8;$ErrorActionPreference='SilentlyContinue'
function TryRun($sb){try{& $sb}catch{$null}}
$isAdm=([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$os=TryRun{$o=Get-CimInstance Win32_OperatingSystem;@{caption=$o.Caption;version=$o.Version;free_kb=$o.FreePhysicalMemory;install_date=if($o.InstallDate){$o.InstallDate.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')};install_days=if($o.InstallDate){[int]((Get-Date)-$o.InstallDate).TotalDays};uptime_h=if($o.LastBootUpTime){[math]::Round(((Get-Date)-$o.LastBootUpTime).TotalHours,1)}}}
$cs=TryRun{$c=Get-CimInstance Win32_ComputerSystem;$enc=@(Get-CimInstance Win32_SystemEnclosure -EA 0|ForEach-Object{$_.ChassisTypes});$port=($c.PCSystemType -eq 2) -or (($enc|Where-Object{$_ -in @(8,9,10,11,12,14,18,21,30,31,32)}).Count -gt 0);@{mfr=$c.Manufacturer;model=$c.Model;name=$c.Name;ram_bytes=$c.TotalPhysicalMemory;portable=$port}}
$bios=TryRun{$b=Get-CimInstance Win32_BIOS;@{ver=$b.SMBIOSBIOSVersion;serial=$b.SerialNumber;year=if($b.ReleaseDate){$b.ReleaseDate.Year}}}
$cpu=TryRun{$p=Get-CimInstance Win32_Processor -Property Name,NumberOfCores,NumberOfLogicalProcessors,MaxClockSpeed,L2CacheSize,L3CacheSize,LoadPercentage,VirtualizationFirmwareEnabled|Select -First 1;$t=TryRun{Get-CimInstance -Namespace root\wmi -ClassName MSAcpi_ThermalZoneTemperature|ForEach-Object{[int][math]::Round(($_.CurrentTemperature/10)-273.15)}|Where-Object{$_ -ge 10 -and $_ -le 125}|Sort-Object -Descending|Select -First 1};@{name=$p.Name;cores=$p.NumberOfCores;threads=$p.NumberOfLogicalProcessors;mhz=$p.MaxClockSpeed;l2=$p.L2CacheSize;l3=$p.L3CacheSize;load=$p.LoadPercentage;virt=$p.VirtualizationFirmwareEnabled;temp=if($t -is [int]){$t}}}
$ramSlots=TryRun{(Get-CimInstance Win32_PhysicalMemoryArray|Measure-Object MemoryDevices -Sum).Sum}
$ram=TryRun{@(Get-CimInstance Win32_PhysicalMemory|ForEach-Object{@{slot=$_.DeviceLocator;mfr=$_.Manufacturer;part=$_.PartNumber;bytes=$_.Capacity;speed=$_.Speed;cfg_speed=$_.ConfiguredClockSpeed;type=if($_.SMBIOSMemoryType){$_.SMBIOSMemoryType}else{$_.MemoryType}}})}
$pf=TryRun{$p=@(Get-CimInstance Win32_PageFileUsage);if($p.Count -gt 0){@{total=($p|Measure-Object AllocatedBaseSize -Sum).Sum;used=($p|Measure-Object CurrentUsage -Sum).Sum}}}
$gpus=TryRun{$vm=@{};try{Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -EA 0|ForEach-Object{$q=$_.'HardwareInformation.qwMemorySize';if($_.DriverDesc -and $q){$b=if($q -is [byte[]]){if($q.Length -ge 8){[BitConverter]::ToUInt64($q,0)}elseif($q.Length -eq 4){[uint64][BitConverter]::ToUInt32($q,0)}else{0}}else{[uint64]$q};if($b -gt 0){$vm[$_.DriverDesc.Trim().ToLowerInvariant()]=$b}}}}catch{};@(Get-CimInstance Win32_VideoController|ForEach-Object{$k=if($_.Name){$_.Name.Trim().ToLowerInvariant()}else{''};@{name=$_.Name;vram=$_.AdapterRAM;vram_qw=$vm[$k];drv=$_.DriverVersion;drv_date=if($_.DriverDate -is [datetime]){$_.DriverDate.ToString('yyyy-MM-dd')};err=$_.ConfigManagerErrorCode;status=$_.Status;w=$_.CurrentHorizontalResolution;h=$_.CurrentVerticalResolution;hz=$_.CurrentRefreshRate}})}
$edid=TryRun{@(Get-CimInstance -Namespace root\wmi -ClassName WmiMonitorID|ForEach-Object{@{mfr=@($_.ManufacturerName);prod=@($_.ProductCodeID);name=@($_.UserFriendlyName);year=$_.YearOfManufacture}})}
$bat=TryRun{$wb=Get-CimInstance Win32_Battery|Select -First 1;$sd=Get-CimInstance -Namespace root\wmi -ClassName BatteryStaticData|Select -First 1;$fc=Get-CimInstance -Namespace root\wmi -ClassName BatteryFullChargedCapacity|Select -First 1;$cc=Get-CimInstance -Namespace root\wmi -ClassName BatteryCycleCount|Select -First 1;$bs=Get-CimInstance -Namespace root\wmi -ClassName BatteryStatus|Select -First 1;if($wb -or $sd -or $fc){@{present=$true;pct=$wb.EstimatedChargeRemaining;status_code=$wb.BatteryStatus;status=$wb.Status;design_v=$wb.DesignVoltage;design_cap=$sd.DesignedCapacity;full_cap=$fc.FullChargedCapacity;cycles=$cc.CycleCount;v=$bs.Voltage;chg_rate=$bs.ChargeRate;dis_rate=$bs.DischargeRate;charging=$bs.Charging}}else{@{present=$false}}}
$disks=TryRun{@(Get-PhysicalDisk|ForEach-Object{$r=try{$_|Get-StorageReliabilityCounter -EA Stop}catch{$null};@{model=$_.FriendlyName;bus=[string]$_.BusType;media=[string]$_.MediaType;size=$_.Size;health=[string]$_.HealthStatus;wear=$r.Wear;temp=$r.Temperature;hours=$r.PowerOnHours;r_err=$r.ReadErrorsTotal;w_err=$r.WriteErrorsTotal}})}
$vols=TryRun{@(Get-Volume|Where-Object{$_.DriveType -eq 'Fixed' -and $_.DriveLetter -and $_.Size -gt 0}|ForEach-Object{@{mount="$($_.DriveLetter):";label=$_.FileSystemLabel;fs=$_.FileSystem;size=$_.Size;free=$_.SizeRemaining}})}
$trim=TryRun{(fsutil behavior query DisableDeleteNotify 2>$null) -join "`n"}
$sec=TryRun{
  $ds=TryRun{(dsregcmd /status 2>$null) -join "`n"};$mdmReg=@(TryRun{Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Enrollments' -EA 0|ForEach-Object{$p=Get-ItemProperty $_.PSPath -EA 0;if($p.EnrollmentState -eq 1 -and ($p.UPN -or $p.DiscoveryServiceFullURL)){"$($p.ProviderID):$($p.UPN)"}}})
  $apReg=[bool](TryRun{$p=Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Provisioning\AutopilotPolicyCache' -EA 0;($p.ProfileAvailable -eq 1) -or ($p.CloudAssignedTenantId -and $p.CloudAssignedTenantId.Trim() -ne '')});$ct=[bool](Get-Service 'rpcnet*' -EA 0)
  $tpm=TryRun{$t=Get-Tpm -EA Stop;@{present=$t.TpmPresent;ready=$t.TpmReady;enabled=$t.TpmEnabled}};$sb=if($isAdm){TryRun{Confirm-SecureBootUEFI -EA Stop}}else{$null}
  $bl=if($isAdm){$v=TryRun{Get-BitLockerVolume -MountPoint $env:SystemDrive -EA Stop};if($v){"$($v.ProtectionStatus) ($($v.VolumeStatus))"}else{TryRun{((manage-bde -status $env:SystemDrive 2>$null)|Select-String 'Protection Status|Conversion Status'|ForEach-Object{$_.Line.Trim()}) -join '; '}}}else{'Unknown (requires Admin)'}
  $oa3=[bool](TryRun{(Get-CimInstance SoftwareLicensingService).OA3xOriginalProductKey});$lic=TryRun{$l=Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationId='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" -Property Description,LicenseStatus,GracePeriodRemaining,KeyManagementServiceMachine|Sort-Object @{e={$_.LicenseStatus -eq 1};d=$true}|Select -First 1;if($l){@{desc=$l.Description;status=$l.LicenseStatus;grace=$l.GracePeriodRemaining;kms=$l.KeyManagementServiceMachine}}}
  @{dsreg=$ds;mdm_reg=$mdmReg;autopilot_reg=$apReg;computrace=$ct;tpm=$tpm;secure_boot=$sb;bitlocker=$bl;oa3_key=$oa3;lic=$lic}}
$stab=TryRun{
  $xp="*[System[TimeCreated[timediff(@SystemTime)<=2592000000] and ((Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41) or (Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting' or @Name='BugCheck'] and EventID=1001) or (Provider[@Name='Microsoft-Windows-WHEA-Logger'] and (EventID=1 or EventID=17 or EventID=18 or EventID=19)) or (Provider[@Name='Display'] and EventID=4101))]]"
  $lim=$false;$ev=@();try{$ev=@(Get-WinEvent -LogName System -FilterXPath $xp -MaxEvents 200 -EA Stop)}catch{if($_.FullyQualifiedErrorId -notmatch 'NoMatchingEventsFound' -and $_.Exception.Message -notmatch 'No events were found'){$lim=$true}}
  $sum=@($ev|Select -First 5|ForEach-Object{$m=($_.Message -replace '\s+',' ').Trim();"$($_.TimeCreated.ToString('yyyy-MM-dd HH:mm')) [$($_.ProviderName) #$($_.Id)] $($m.Substring(0,[math]::Min(90,$m.Length)))"})
  @{kp41=@($ev|Where-Object{$_.Id -eq 41}).Count;bsod=@($ev|Where-Object{$_.Id -eq 1001}).Count;whea=@($ev|Where-Object{$_.ProviderName -eq 'Microsoft-Windows-WHEA-Logger'}).Count;tdr=@($ev|Where-Object{$_.Id -eq 4101}).Count;minidumps=@(Get-ChildItem (Join-Path $env:SystemRoot 'Minidump\*.dmp') -EA 0).Count;crashes=$sum;log_limited=$lim}}
$periph=TryRun{
  $pnp=@(Get-CimInstance Win32_PnPEntity -Property Name,ConfigManagerErrorCode,PNPClass,Status);$prob=@($pnp|Where-Object{$_.ConfigManagerErrorCode -and $_.ConfigManagerErrorCode -ne 0}|ForEach-Object{@{name=$_.Name;code=$_.ConfigManagerErrorCode;cls=$_.PNPClass}});$wifi=TryRun{(netsh wlan show interfaces 2>$null) -join "`n"}
  @{problems=$prob;wifi_raw=$wifi;bt=(($pnp|Where-Object{$_.PNPClass -eq 'Bluetooth'}).Count -gt 0);cams=@($pnp|Where-Object{$_.PNPClass -in @('Camera','Image') -and $_.Status -eq 'OK'}|ForEach-Object{$_.Name}|Select -Unique -First 6);audio=@($pnp|Where-Object{$_.PNPClass -in @('AudioEndpoint','MEDIA') -and $_.Status -eq 'OK'}|ForEach-Object{$_.Name}|Select -Unique -First 8);bio=@($pnp|Where-Object{$_.PNPClass -eq 'Biometric'}|ForEach-Object{$_.Name}|Select -Unique -First 4);usb_count=@($pnp|Where-Object{$_.PNPClass -eq 'USB' -and $_.Status -eq 'OK'}).Count}}
@{os=$os;cs=$cs;bios=$bios;cpu=$cpu;ram_slots=$ramSlots;ram=$ram;pf=$pf;gpus=$gpus;edid=$edid;bat=$bat;disks=$disks;vols=$vols;trim=$trim;sec=$sec;stab=$stab;periph=$periph}|ConvertTo-Json -Depth 6 -Compress
"#;

/// Pure cross-platform parser converting batched Windows JSON into `RawSystemSnapshot`.
pub fn parse_windows_json(raw: &str, is_admin: bool) -> RawSystemSnapshot {
    let mut snap = RawSystemSnapshot { collected_at_utc: current_utc_iso8601(), os_family: "windows".into(), is_admin, ..Default::default() };
    snap.specs.arch = std::env::consts::ARCH.into();
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    // Slice outer JSON object so stray cmdlet warnings on stdout do not discard all sections.
    let json_slice = match (trimmed.find('{'), trimmed.rfind('}')) { (Some(s), Some(e)) if e >= s => &trimmed[s..=e], _ => trimmed };
    let Ok(v) = serde_json::from_str::<Value>(json_slice) else {
        if !trimmed.is_empty() { snap.notes.push("Failed to parse PowerShell JSON output.".into()); }
        snap.stability.log_access_limited = !is_admin;
        return snap;
    };
    snap.specs = parse_specs(&v); snap.security = parse_security(v.get("sec")); snap.battery = parse_battery(v.get("bat"));
    snap.disks = parse_disks(v.get("disks")); snap.volumes = parse_volumes(v.get("vols")); snap.trim_enabled = parse_trim(str_at(&v, "trim").as_deref());
    snap.stability = parse_stability(&v, is_admin); snap.peripherals = parse_peripherals(v.get("periph"));
    snap
}

/// Enriches matching NVIDIA `GpuInfo` entries from `nvidia-smi --format=csv,noheader,nounits`.
pub fn apply_nvidia_smi_csv(raw: &str, gpus: &mut [GpuInfo]) {
    for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let c: Vec<&str> = line.split(',').map(str::trim).collect();
        if c.len() < 7 || c[0].is_empty() { continue; }
        let nl = c[0].to_ascii_lowercase();
        let idx = gpus.iter().position(|g| {
            let gl = g.name.to_ascii_lowercase();
            !gl.is_empty() && (gl == nl || gl.contains(&nl) || nl.contains(&gl))
        }).or_else(|| gpus.iter().position(|g| g.name.to_ascii_lowercase().contains("nvidia") && g.temperature_c.is_none() && g.pcie_info.is_none()));
        let Some(g) = idx.map(|i| &mut gpus[i]) else { continue };
        if let Ok(m) = c[1].parse::<f64>() { if m > 0.0 { g.vram_mb = Some(m.round() as u64); } }
        if let Ok(t) = c[2].parse::<i32>() { if (0..=150).contains(&t) { g.temperature_c = Some(t); } }
        if let Ok(u) = c[3].parse::<u8>() { g.utilization_pct = Some(u.min(100)); }
        if let Ok(w) = c[4].parse::<f64>() { if w >= 0.0 { g.power_watts = Some((w * 10.0).round() / 10.0); } }
        if let (Ok(pg), Ok(pw)) = (c[5].parse::<u8>(), c[6].parse::<u8>()) { if pg > 0 && pw > 0 { g.pcie_info = Some(format!("Gen{pg} x{pw}")); } }
    }
}

fn parse_gpus_and_primary_mode(v: &Value) -> (Vec<GpuInfo>, String, Option<u32>) {
    let (mut res, mut hz) = (String::new(), None);
    let gpus = as_items(v.get("gpus")).into_iter().map(|g| {
        if let (Some(w), Some(h)) = (u64_at(g, "w"), u64_at(g, "h")) {
            if w > 0 && h > 0 && res.is_empty() { res = format!("{w}x{h}"); hz = u64_at(g, "hz").filter(|&z| z > 0).map(|z| z as u32); }
        }
        GpuInfo { name: str_at(g, "name").unwrap_or_default(), vram_mb: u64_at(g, "vram_qw").filter(|&b| b > 0).or_else(|| u64_at(g, "vram").filter(|&b| b > 0)).map(|b| b / 1_048_576), driver_version: str_at(g, "drv").unwrap_or_default(), driver_date: str_at(g, "drv_date"), error_code: u64_at(g, "err").unwrap_or(0) as u32, status: str_at(g, "status").unwrap_or_default(), ..Default::default() }
    }).collect();
    (gpus, res, hz)
}

fn parse_ram_and_memory(v: &Value, os: Option<&Value>, cs: Option<&Value>, pf: Option<&Value>) -> (f64, Vec<RamStick>, MemorySummary) {
    let total_ram_gb = cs.and_then(|x| f64_at(x, "ram_bytes")).map(|b| (b / 1_073_741_824.0 * 10.0).round() / 10.0).unwrap_or(0.0);
    let (used_gb, used_pct) = match os.and_then(|x| f64_at(x, "free_kb")).filter(|_| total_ram_gb > 0.0) {
        Some(fk) => { let u = (total_ram_gb - fk / 1_048_576.0).max(0.0); (Some((u * 10.0).round() / 10.0), Some(((u / total_ram_gb).clamp(0.0, 1.0) * 1000.0).round() / 10.0)) }
        None => (None, None),
    };
    let ram_sticks: Vec<RamStick> = as_items(v.get("ram")).into_iter().map(|r| RamStick {
        slot: str_at(r, "slot").unwrap_or_default(), manufacturer: str_at(r, "mfr").unwrap_or_default(), part_number: str_at(r, "part").unwrap_or_default(),
        capacity_gb: f64_at(r, "bytes").map(|b| b / 1_073_741_824.0).unwrap_or(0.0), speed_mhz: u64_at(r, "speed").map(|s| s as u32),
        configured_mhz: u64_at(r, "cfg_speed").map(|s| s as u32), memory_type: map_smbios_mem_type(r.get("type")),
    }).collect();
    let memory = MemorySummary { used_gb, used_pct, swap_total_mb: pf.and_then(|x| u64_at(x, "total")), swap_used_mb: pf.and_then(|x| u64_at(x, "used")), channel_mode: infer_channel_mode(&ram_sticks) };
    (total_ram_gb, ram_sticks, memory)
}

fn parse_displays_edid(v: &Value, primary_res: &str, primary_hz: Option<u32>) -> Vec<DisplayPanel> {
    as_items(v.get("edid")).into_iter().enumerate().map(|(i, d)| {
        let (mfr, prod, name) = (decode_edid(d.get("mfr")), decode_edid(d.get("prod")), decode_edid(d.get("name")));
        DisplayPanel { name: if name.is_empty() { format!("{mfr} {prod}").trim().into() } else { name }, manufacturer_code: mfr, product_code: prod, manufacture_year: u64_at(d, "year").filter(|&y| y > 1990).map(|y| y as u16), resolution: if i == 0 { primary_res.into() } else { String::new() }, refresh_rate_hz: if i == 0 { primary_hz } else { None } }
    }).collect()
}

fn parse_specs(v: &Value) -> SpecsForensics {
    let (os, cs, bios, cpu, pf) = (v.get("os"), v.get("cs"), v.get("bios"), v.get("cpu"), v.get("pf"));
    let (gpus, res, hz) = parse_gpus_and_primary_mode(v);
    let (total_ram_gb, ram_sticks, memory) = parse_ram_and_memory(v, os, cs, pf);
    let displays = parse_displays_edid(v, &res, hz);
    SpecsForensics {
        os_name: os.and_then(|x| str_at(x, "caption")).unwrap_or_default(), os_version: os.and_then(|x| str_at(x, "version")).unwrap_or_default(),
        arch: std::env::consts::ARCH.into(), hostname: cs.and_then(|x| str_at(x, "name")).unwrap_or_default(),
        manufacturer: cs.and_then(|x| str_at(x, "mfr")).unwrap_or_default(), model: cs.and_then(|x| str_at(x, "model")).unwrap_or_default(),
        serial_number: bios.and_then(|x| str_at(x, "serial")).unwrap_or_default(), bios_version: bios.and_then(|x| str_at(x, "ver")).unwrap_or_default(),
        bios_year: bios.and_then(|x| u64_at(x, "year")).map(|y| y as u16), is_portable_chassis: cs.and_then(|x| x.get("portable")).and_then(Value::as_bool),
        cpu_model: cpu.and_then(|x| str_at(x, "name")).unwrap_or_default(), cpu_cores: cpu.and_then(|x| u64_at(x, "cores")).unwrap_or(0) as u32,
        cpu_threads: cpu.and_then(|x| u64_at(x, "threads")).unwrap_or(0) as u32, cpu_base_mhz: cpu.and_then(|x| u64_at(x, "mhz")).map(|m| m as u32),
        cpu_l2_kb: cpu.and_then(|x| u64_at(x, "l2")).filter(|&n| n > 0).map(|n| n as u32), cpu_l3_kb: cpu.and_then(|x| u64_at(x, "l3")).filter(|&n| n > 0).map(|n| n as u32),
        cpu_load_pct: cpu.and_then(|x| u64_at(x, "load")).map(|l| l.min(100) as u8), cpu_temp_c: cpu.and_then(|x| x.get("temp")).and_then(Value::as_i64).filter(|&t| (10..=125).contains(&t)).map(|t| t as i32),
        virtualization_enabled: cpu.and_then(|x| x.get("virt")).and_then(Value::as_bool), total_ram_gb, ram_slots_total: u64_at(v, "ram_slots").map(|n| n as u32),
        ram_sticks, memory, gpus, gpu_tdr_reset_count_30d: v.get("stab").and_then(|x| u64_at(x, "tdr")).unwrap_or(0) as u32, uptime_hours: os.and_then(|x| f64_at(x, "uptime_h")),
        displays,
    }
}

fn infer_channel_mode(sticks: &[RamStick]) -> String {
    if sticks.is_empty() { return "Unknown".into(); }
    if sticks.len() == 1 { return "Single-Channel".into(); }
    let mut chs: Vec<char> = Vec::new();
    for s in sticks {
        let lo = s.slot.to_ascii_lowercase();
        let ch = lo.find("channel").and_then(|i| lo[i + 7..].trim_start_matches([' ', '_', '-']).chars().next()).filter(|c| ('a'..='h').contains(c))
            .or_else(|| lo.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|tok| match tok.strip_prefix("dimm").unwrap_or(tok).as_bytes() {
                [c @ b'a'..=b'h', d] if d.is_ascii_digit() => Some(*c as char),
                _ => None,
            }));
        if let Some(c) = ch { if !chs.contains(&c) { chs.push(c); } }
    }
    let n = sticks.len();
    match chs.len() {
        1 => format!("Single-Channel ({n} DIMMs)"),
        2 => if n == 2 { "Dual-Channel".into() } else { format!("Dual-Channel ({n} DIMMs)") },
        4 => "Quad-Channel".into(),
        c if c > 2 => format!("{c}-Channel ({n} DIMMs)"),
        _ => match n { 2 => "Dual-Channel".into(), 4 => "Dual-Channel (4 DIMMs)".into(), _ => format!("Multi-Channel ({n} DIMMs)") },
    }
}

fn parse_security(sec: Option<&Value>) -> SecurityForensics {
    let Some(s) = sec else { return SecurityForensics::default() };
    let (mut az, mut dom, mut ent, mut mdm_url, mut tenant) = (false, false, false, String::new(), String::new());
    for (k, val) in str_at(s, "dsreg").unwrap_or_default().lines().filter_map(|l| l.split_once(':')) {
        let (k, val) = (k.trim(), val.trim());
        if k.eq_ignore_ascii_case("AzureAdJoined") { az = val.eq_ignore_ascii_case("YES"); }
        else if k.eq_ignore_ascii_case("DomainJoined") { dom = val.eq_ignore_ascii_case("YES"); }
        else if k.eq_ignore_ascii_case("EnterpriseJoined") { ent = val.eq_ignore_ascii_case("YES"); }
        else if k.eq_ignore_ascii_case("MdmUrl") && !val.is_empty() && !val.eq_ignore_ascii_case("N/A") { mdm_url = val.into(); }
        else if k.eq_ignore_ascii_case("TenantName") && !val.is_empty() { tenant = val.into(); }
    }
    let mdm_reg = str_list(s.get("mdm_reg"));
    let ap_reg = s.get("autopilot_reg").and_then(Value::as_bool).unwrap_or(false);
    let mut tags = Vec::new();
    if !mdm_url.is_empty() { tags.push(format!("MdmUrl={mdm_url}")); }
    if !tenant.is_empty() { tags.push(format!("Tenant={tenant}")); }
    if !mdm_reg.is_empty() { tags.push(format!("Registry({})", mdm_reg.len())); }
    if ap_reg { tags.push("AutopilotPolicyCache".into()); }
    let tpm_or_sip = match s.get("tpm") {
        Some(t) if t.get("ready").and_then(Value::as_bool) == Some(true) => "TPM Ready",
        Some(t) if t.get("present").and_then(Value::as_bool) == Some(true) => "TPM Present (Not Ready)",
        Some(t) if t.get("present").and_then(Value::as_bool) == Some(false) => "No TPM",
        _ => "Unknown (requires Admin)",
    }.into();
    let secure_boot = match s.get("secure_boot").and_then(Value::as_bool) { Some(true) => "Enabled", Some(false) => "Disabled", None => "Unsupported/Unknown" }.into();
    let (license_status, kms_crack_suspected) = parse_license(s.get("lic"), s.get("oa3_key").and_then(Value::as_bool).unwrap_or(false));
    SecurityForensics {
        mdm_enrolled: Some(!mdm_url.is_empty() || !mdm_reg.is_empty() || ap_reg), mdm_details: if tags.is_empty() { "No MDM/Autopilot detected".into() } else { tags.join(" | ") },
        autopilot_or_domain_joined: Some(az || dom || ent || ap_reg), computrace_active: s.get("computrace").and_then(Value::as_bool),
        bitlocker_or_filevault: str_at(s, "bitlocker").unwrap_or_else(|| "Unknown".into()), tpm_or_sip, secure_boot, license_status, kms_crack_suspected, ..Default::default()
    }
}

fn parse_license(lic: Option<&Value>, oa3: bool) -> (String, bool) {
    let Some(l) = lic else { return (if oa3 { "OEM Key in BIOS (status unknown)".into() } else { "Unknown".into() }, false) };
    let (desc, status, grace, kms) = (str_at(l, "desc").unwrap_or_default(), u64_at(l, "status").unwrap_or(0), u64_at(l, "grace").unwrap_or(0), str_at(l, "kms").unwrap_or_default());
    let up = desc.to_ascii_uppercase();
    if up.contains("KMS") || !kms.is_empty() || (up.contains("VOLUME") && (1..=270_000).contains(&grace)) {
        (format!("Volume KMS (180-day activation, {}d left)", grace / 1440), true)
    } else if status == 1 { (format!("Licensed ({})", if oa3 || up.contains("OEM") { "OEM/UEFI" } else { "Retail/Digital" }), false) }
    else { ("Unlicensed / Expired".into(), false) }
}

fn parse_battery(bat: Option<&Value>) -> BatteryForensics {
    let Some(b) = bat.filter(|x| x.get("present").and_then(Value::as_bool) == Some(true)) else { return BatteryForensics::default() };
    let (design, full) = (u64_at(b, "design_cap").filter(|&x| x > 0), u64_at(b, "full_cap").filter(|&x| x > 0));
    let is_charging = b.get("charging").and_then(Value::as_bool).or_else(|| u64_at(b, "status_code").map(|c| matches!(c, 2 | 6 | 7 | 8 | 9)));
    let rate_mw = u64_at(b, "chg_rate").filter(|&r| r > 0 && r < 500_000).or_else(|| u64_at(b, "dis_rate").filter(|&r| r > 0 && r < 500_000));
    BatteryForensics {
        present: true, capacity_unit: "mWh".into(), design_capacity_mwh: design, full_charge_capacity_mwh: full,
        health_pct: design.zip(full).map(|(d, f)| ((f as f64 / d as f64) * 1000.0).round() / 10.0),
        cycle_count: u64_at(b, "cycles").map(|c| c as u32), charge_pct: u64_at(b, "pct").map(|p| p.min(100) as u8), is_charging,
        voltage_mv: u64_at(b, "v").filter(|&x| x > 0).or_else(|| u64_at(b, "design_v").filter(|&x| x > 0)).map(|x| x as u32),
        power_watts: rate_mw.map(|mw| (mw as f64 / 100.0).round() / 10.0), adapter_watts: None,
        status_text: match is_charging { Some(true) => "Charging".into(), Some(false) => "Discharging".into(), None => str_at(b, "status").unwrap_or_else(|| "Present".into()) },
    }
}

fn parse_disks(disks: Option<&Value>) -> Vec<StorageDisk> {
    as_items(disks).into_iter().map(|d| StorageDisk {
        model: str_at(d, "model").unwrap_or_else(|| "Unknown Disk".into()), bus_type: str_at(d, "bus").unwrap_or_else(|| "Unknown".into()),
        media_type: str_at(d, "media").unwrap_or_else(|| "Unknown".into()), size_gb: f64_at(d, "size").map(|b| (b / 1_000_000_000.0).round()).unwrap_or(0.0),
        smart_status: str_at(d, "health").unwrap_or_else(|| "Unknown".into()), wear_pct: u64_at(d, "wear").map(|w| w.min(100) as u8),
        temperature_c: d.get("temp").and_then(Value::as_i64).filter(|&t| t > 0 && t < 150).map(|t| t as i32),
        power_on_hours: u64_at(d, "hours"), read_errors: u64_at(d, "r_err"), write_errors: u64_at(d, "w_err"), source: "Windows Storage".into(), ..Default::default()
    }).collect()
}

fn parse_volumes(vols: Option<&Value>) -> Vec<VolumeInfo> {
    as_items(vols).into_iter().filter_map(|v| {
        let size = f64_at(v, "size").filter(|&s| s > 0.0)?;
        let free = f64_at(v, "free").unwrap_or(0.0).clamp(0.0, size);
        Some(VolumeInfo {
            mount: str_at(v, "mount")?, label: str_at(v, "label").unwrap_or_default(), fs: str_at(v, "fs").unwrap_or_default(),
            total_gb: (size / 1_073_741_824.0 * 10.0).round() / 10.0, free_gb: (free / 1_073_741_824.0 * 10.0).round() / 10.0,
            free_pct: ((free / size) * 1000.0).round() / 10.0,
        })
    }).collect()
}

fn parse_trim(raw: Option<&str>) -> Option<bool> {
    let text = raw?;
    let line = text.lines().find(|l| l.to_ascii_uppercase().contains("NTFS") && l.contains('='))
        .or_else(|| text.lines().find(|l| l.to_ascii_lowercase().contains("disabledeletenotify") && l.contains('=')))?;
    match line.split_once('=')?.1.trim().chars().next()? { '0' => Some(true), '1' => Some(false), _ => None }
}

fn parse_stability(v: &Value, is_admin: bool) -> StabilityForensics {
    let (os, st) = (v.get("os"), v.get("stab"));
    StabilityForensics {
        os_install_date: os.and_then(|x| str_at(x, "install_date")), os_install_age_days: os.and_then(|x| u64_at(x, "install_days")),
        kernel_power_41_count: st.and_then(|x| u64_at(x, "kp41")).unwrap_or(0) as u32, bugcheck_bsod_count: st.and_then(|x| u64_at(x, "bsod")).unwrap_or(0) as u32,
        minidump_count: st.and_then(|x| u64_at(x, "minidumps")).unwrap_or(0) as u32, whea_hardware_error_count: st.and_then(|x| u64_at(x, "whea")).unwrap_or(0) as u32,
        mac_panic_count: 0, recent_crash_summaries: st.map(|x| str_list(x.get("crashes")).into_iter().take(5).collect()).unwrap_or_default(),
        log_access_limited: st.and_then(|x| x.get("log_limited")).and_then(Value::as_bool).unwrap_or(!is_admin),
    }
}

fn parse_peripherals(periph: Option<&Value>) -> PeripheralForensics {
    let Some(p) = periph else { return PeripheralForensics::default() };
    let mut out = PeripheralForensics {
        problem_devices: as_items(p.get("problems")).into_iter().map(|d| ProblemDevice {
            name: str_at(d, "name").unwrap_or_else(|| "Unknown Device".into()), error_code: u64_at(d, "code").unwrap_or(0) as u32, device_class: str_at(d, "cls").unwrap_or_default(),
        }).collect(),
        bluetooth_present: p.get("bt").and_then(Value::as_bool), camera_names: str_list(p.get("cams")),
        audio_devices: str_list(p.get("audio")), biometric_devices: str_list(p.get("bio")),
        usb_device_count: u64_at(p, "usb_count").unwrap_or(0) as u32, ..Default::default()
    };
    // ponytail: parses English netsh labels; use Native Wi-Fi API if localized Windows support is required.
    for (k, val) in str_at(p, "wifi_raw").unwrap_or_default().lines().filter_map(|l| l.split_once(':')) {
        let (k, val) = (k.trim(), val.trim());
        if k.eq_ignore_ascii_case("Description") && out.wifi_adapter.is_empty() { out.wifi_adapter = val.into(); }
        else if k.eq_ignore_ascii_case("Signal") { out.wifi_signal_pct = val.trim_end_matches('%').trim().parse().ok(); }
        else if k.eq_ignore_ascii_case("Rssi") { out.wifi_rssi_dbm = val.parse().ok(); }
        else if k.to_ascii_lowercase().starts_with("receive rate") || k.to_ascii_lowercase().starts_with("transmit rate") {
            if let Ok(r) = val.parse::<f64>() { let mbps = r.round() as u32; out.wifi_link_mbps = Some(out.wifi_link_mbps.map_or(mbps, |prev| prev.max(mbps))); }
        }
    }
    out
}

fn decode_edid(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().into(),
        Some(Value::Array(arr)) => arr.iter().filter_map(Value::as_u64).take_while(|&c| c != 0).filter_map(|c| char::from_u32(c as u32)).filter(|c| c.is_ascii_graphic() || *c == ' ').collect::<String>().trim().into(),
        _ => String::new(),
    }
}
fn map_smbios_mem_type(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().into(),
        Some(v) => match v.as_u64().unwrap_or(0) { 20 => "DDR", 21 => "DDR2", 24 => "DDR3", 26 => "DDR4", 27 => "LPDDR", 28 => "LPDDR2", 29 => "LPDDR3", 30 => "LPDDR4", 34 => "DDR5", 35 => "LPDDR5", _ => "Unknown" }.into(),
        None => "Unknown".into(),
    }
}
fn as_items(val: Option<&Value>) -> Vec<&Value> { match val { Some(Value::Array(a)) => a.iter().collect(), Some(Value::Object(_)) => val.into_iter().collect(), _ => Vec::new() } }
fn str_list(val: Option<&Value>) -> Vec<String> { as_items(val).into_iter().filter_map(Value::as_str).map(|s| s.trim().into()).filter(|s: &String| !s.is_empty()).collect() }
fn str_at(v: &Value, k: &str) -> Option<String> { v.get(k).and_then(Value::as_str).map(|s| s.trim().into()).filter(|s: &String| !s.is_empty()) }
fn u64_at(v: &Value, k: &str) -> Option<u64> { v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))) }
fn f64_at(v: &Value, k: &str) -> Option<f64> { v.get(k).and_then(Value::as_f64) }

#[cfg(test)]
mod tests {
    use super::{apply_nvidia_smi_csv, parse_windows_json};
    use crate::models::StorageDisk;
    use crate::platform::smartctl::merge_smartctl_disks;

    const FIXTURE: &str = r#"{
      "os":{"caption":"Microsoft Windows 11 Pro","version":"10.0.22631","free_kb":4194304,"install_date":"2026-12-16T08:00:00Z","install_days":4,"uptime_h":3.5},
      "cs":{"mfr":"LENOVO","model":"21CB000BUS","name":"THINKPAD-X1","ram_bytes":17179869184},
      "bios":{"ver":"N3AET79W","serial":"PF3X9999","year":2024},
      "cpu":{"name":"12th Gen Intel(R) Core(TM) i7-1260P","cores":12,"threads":16,"mhz":2100,"l2":9216,"l3":18432,"load":23,"virt":true,"temp":54},
      "ram_slots":2,"ram":[{"slot":"ChannelA-DIMM0","mfr":"SK Hynix","part":"HMCG78","bytes":8589934592,"speed":5200,"cfg_speed":4800,"type":35},{"slot":"ChannelB-DIMM0","mfr":"SK Hynix","part":"HMCG78","bytes":8589934592,"speed":5200,"cfg_speed":4800,"type":35}],
      "pf":{"total":8192,"used":1536},
      "gpus":[{"name":"NVIDIA RTX 3060","vram":4294967295,"vram_qw":12884901888,"drv":"31.0.15","drv_date":"2026-10-15","err":43,"status":"Error","w":1920,"h":1200,"hz":60}],
      "edid":[{"mfr":[76,71,68,0],"prod":[48,54,70,57,0],"name":[76,71,32,73,80,83,0],"year":2023}],
      "bat":{"present":true,"pct":78,"status_code":1,"design_cap":57000,"full_cap":45600,"cycles":245,"v":15420,"chg_rate":0,"dis_rate":14500,"charging":false},
      "disks":[{"model":"Samsung PM9A1 512GB","bus":"NVMe","media":"SSD","size":512110190592,"health":"Healthy","wear":12,"temp":41,"hours":1850,"r_err":0,"w_err":1}],
      "vols":[{"mount":"C:","label":"OS","fs":"NTFS","size":536870912000,"free":53687091200}],
      "trim":"NTFS DisableDeleteNotify = 0  (Disabled)\nReFS DisableDeleteNotify = 0  (Disabled)",
      "sec":{"dsreg":"AzureAdJoined : YES\nDomainJoined : NO\nMdmUrl : https://enrollment.manage.microsoft.com\nTenantName : AcmeCorp","mdm_reg":["MSDM:u@acme.com"],"autopilot_reg":true,"computrace":true,"tpm":{"present":true,"ready":true,"enabled":true},"secure_boot":true,"bitlocker":"On (FullyEncrypted)","oa3_key":false,"lic":{"desc":"Windows(R) Operating System, VOLUME_KMSCLIENT channel","status":1,"grace":259200,"kms":"kms.digiboy.ir"}},
      "stab":{"kp41":2,"bsod":1,"whea":4,"tdr":3,"minidumps":3,"crashes":["2026-12-18 [BugCheck #1001] 0x00000116"],"log_limited":false},
      "periph":{"problems":[{"name":"NVIDIA RTX 3060","code":43,"cls":"Display"}],"wifi_raw":"  Description : Intel(R) Wi-Fi 6E AX211\n  Receive rate (Mbps) : 866.7\n  Transmit rate (Mbps) : 1201\n  Signal : 84%\n  Rssi : -56","bt":true,"cams":["Integrated Camera"],"audio":["Realtek Audio"],"bio":["Synaptics FP"],"usb_count":7}
    }"#;

    #[test]
    fn parses_full_windows_forensics_fixture() {
        let mut s = parse_windows_json(FIXTURE, true);
        assert_eq!((&s.os_family[..], s.is_admin, &s.specs.ram_sticks[0].memory_type[..]), ("windows", true, "LPDDR5"));
        assert_eq!((s.specs.cpu_l2_kb, s.specs.cpu_l3_kb, s.specs.cpu_load_pct, s.specs.cpu_temp_c, s.specs.virtualization_enabled), (Some(9216), Some(18432), Some(23), Some(54), Some(true)));
        assert_eq!((s.specs.memory.used_gb, s.specs.memory.used_pct, s.specs.memory.swap_total_mb, s.specs.memory.swap_used_mb, &s.specs.memory.channel_mode[..]), (Some(12.0), Some(75.0), Some(8192), Some(1536), "Dual-Channel"));
        assert_eq!((s.specs.gpus[0].error_code, s.specs.gpus[0].vram_mb, s.specs.gpus[0].driver_date.as_deref(), s.specs.gpu_tdr_reset_count_30d), (43, Some(12288), Some("2026-10-15"), 3));
        apply_nvidia_smi_csv("NVIDIA GeForce RTX 3060, 12288, 61, 42, 118.45, 4, 16\n", &mut s.specs.gpus);
        assert_eq!((s.specs.gpus[0].vram_mb, s.specs.gpus[0].temperature_c, s.specs.gpus[0].utilization_pct, s.specs.gpus[0].power_watts, s.specs.gpus[0].pcie_info.as_deref()), (Some(12288), Some(61), Some(42), Some(118.5), Some("Gen4 x16")));
        assert_eq!((&s.volumes[0].mount[..], s.volumes[0].total_gb, s.volumes[0].free_gb, s.volumes[0].free_pct, s.trim_enabled), ("C:", 500.0, 50.0, 10.0, Some(true)));
        assert_eq!((&s.specs.displays[0].manufacturer_code[..], &s.specs.displays[0].product_code[..], &s.specs.displays[0].name[..]), ("LGD", "06F9", "LG IPS"));
        assert_eq!((&s.specs.displays[0].resolution[..], s.specs.displays[0].refresh_rate_hz), ("1920x1200", Some(60)));
        assert_eq!((s.security.mdm_enrolled, s.security.autopilot_or_domain_joined, s.security.computrace_active, s.security.kms_crack_suspected), (Some(true), Some(true), Some(true), true));
        assert_eq!((s.battery.health_pct, s.battery.power_watts, s.battery.cycle_count), (Some(80.0), Some(14.5), Some(245)));
        assert_eq!((s.disks[0].wear_pct, s.disks[0].power_on_hours, s.disks[0].write_errors), (Some(12), Some(1850), Some(1)));
        assert_eq!((s.stability.kernel_power_41_count, s.stability.bugcheck_bsod_count, s.stability.whea_hardware_error_count, s.stability.minidump_count), (2, 1, 4, 3));
        assert_eq!((s.peripherals.problem_devices[0].error_code, &s.peripherals.wifi_adapter[..], s.peripherals.wifi_signal_pct, s.peripherals.wifi_link_mbps, s.peripherals.wifi_rssi_dbm), (43, "Intel(R) Wi-Fi 6E AX211", Some(84), Some(1201), Some(-56)));
    }

    #[test]
    fn handles_non_admin_oem_smartctl_merge_and_noisy_stdout() {
        let raw = "WARNING: stray cmdlet line\n{\"os\":{\"caption\":\"Windows 11 Home\"},\"trim\":\"NTFS DisableDeleteNotify = 1 (Enabled)\",\"gpus\":[{\"name\":\"Intel Iris Xe\",\"vram\":2147483648}],\"sec\":{\"oa3_key\":true,\"lic\":{\"desc\":\"Windows(R) OEM_DM channel\",\"status\":1,\"grace\":0,\"kms\":\"\"}},\"stab\":{\"kp41\":0,\"bsod\":0,\"whea\":0,\"minidumps\":0,\"log_limited\":true}}";
        let s = parse_windows_json(raw, false);
        assert!(!s.is_admin && s.stability.log_access_limited && !s.security.kms_crack_suspected && !s.battery.present && s.trim_enabled == Some(false) && s.specs.gpus[0].vram_mb == Some(2048));
        assert!(s.security.license_status.contains("OEM"));
        let broken = parse_windows_json("not-json", false);
        assert!(broken.stability.log_access_limited && !broken.notes.is_empty());
        let mut disks = vec![StorageDisk { model: "Samsung PM9A1".into(), smart_status: "Healthy".into(), source: "Windows Storage".into(), ..Default::default() }];
        merge_smartctl_disks(&mut disks, vec![StorageDisk { model: "Samsung PM9A1 512GB".into(), tbw_tb: Some(18.5), media_errors: Some(0), smart_status: "Healthy (Verified)".into(), source: "smartctl".into(), ..Default::default() }]);
        assert_eq!((disks.len(), disks[0].tbw_tb, &disks[0].source[..]), (1, Some(18.5), "Windows Storage+smartctl"));
        // Regression: HP/OEM slot names with trailing parens or bare "DIMM" must never panic.
        let hp = vec![super::RamStick { slot: "Bottom-Slot 1(left)".into(), ..Default::default() }, super::RamStick { slot: "Bottom-Slot 2(right)".into(), ..Default::default() }];
        assert_eq!(super::infer_channel_mode(&hp), "Dual-Channel");
        let bare = vec![super::RamStick { slot: "DIMM 0".into(), ..Default::default() }, super::RamStick { slot: "".into(), ..Default::default() }];
        assert_eq!(super::infer_channel_mode(&bare), "Dual-Channel");
    }
}
