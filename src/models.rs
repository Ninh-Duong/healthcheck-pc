use serde::{Deserialize, Serialize};

/// Centralized hardware calibration thresholds (Ponytail: single calibration table).
pub struct Thresholds;

impl Thresholds {
    pub const BATTERY_HEALTH_WARN: f64 = 80.0;
    pub const BATTERY_HEALTH_CRIT: f64 = 65.0;
    pub const BATTERY_CYCLE_WARN: u32 = 500;
    pub const BATTERY_CYCLE_CRIT: u32 = 800;
    pub const BATTERY_STRESS_DROP_WARN: u8 = 5;
    pub const BATTERY_RESET_HEALTH_PCT: f64 = 98.0;
    pub const BATTERY_SWAP_HEALTH_PCT: f64 = 95.0;
    pub const ADAPTER_MIN_WATTS: u32 = 25;

    pub const SSD_WEAR_WARN: u8 = 50;
    pub const SSD_WEAR_CRIT: u8 = 80;
    pub const SSD_SPARE_WARN: u8 = 20;
    pub const SSD_TEMP_WARN_C: i32 = 55;
    pub const SSD_TEMP_CRIT_C: i32 = 70;
    pub const SSD_HOURS_HIGH: u64 = 10_000;
    pub const SSD_CROSSCHECK_OLD_HOURS: u64 = 1_500;
    pub const BATTERY_CROSSCHECK_LOW_CYCLES: u32 = 20;
    pub const DISK_FREE_WARN_PCT: f64 = 15.0;
    pub const DISK_FREE_CRIT_PCT: f64 = 8.0;

    pub const RAM_USED_WARN_PCT: f64 = 85.0;
    pub const GPU_TEMP_WARN_C: i32 = 80;
    pub const GPU_TEMP_CRIT_C: i32 = 90;
    pub const GPU_TDR_WARN_COUNT: u32 = 1;
    pub const GPU_TDR_CRIT_COUNT: u32 = 3;

    pub const OS_FRESH_INSTALL_DAYS: u64 = 7;
    pub const CRASH_COUNT_WARN: u32 = 1;
    pub const CRASH_COUNT_CRIT: u32 = 3;

    pub const THROTTLE_WARN_PCT: f64 = 15.0;
    pub const THROTTLE_CRIT_PCT: f64 = 25.0;
    pub const EDID_BIOS_YEAR_DIFF_WARN: u16 = 2;

    pub const WIFI_RSSI_WEAK_DBM: i32 = -75;
    pub const WIFI_SIGNAL_WEAK_PCT: u8 = 45;
    pub const KEY_CHATTER_MS: u128 = 35;

    pub const HEALTH_GOOD_MIN: u8 = 85;
    pub const HEALTH_WARN_MIN: u8 = 65;
    pub const CRITICAL_ALERT_CAP_PCT: u8 = 49;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang { #[default] En, Vi }

impl Lang {
    pub fn tr<'a>(self, en: &'a str, vi: &'a str) -> &'a str { match self { Self::En => en, Self::Vi => vi } }
    pub fn code(self) -> &'static str { match self { Self::En => "en", Self::Vi => "vi" } }
    pub fn name(self) -> &'static str { match self { Self::En => "English", Self::Vi => "Tieng Viet" } }
    pub fn toggle(self) -> Self { match self { Self::En => Self::Vi, Self::Vi => Self::En } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeviceKind { #[default] Desktop, Laptop }

impl DeviceKind {
    pub fn label(self, lang: Lang) -> &'static str {
        match self { Self::Desktop => lang.tr("Desktop PC", "PC De Ban (Desktop)"), Self::Laptop => lang.tr("Laptop", "Laptop") }
    }
    pub fn slug(self) -> &'static str { match self { Self::Desktop => "desktop", Self::Laptop => "laptop" } }
    pub fn toggle(self) -> Self { match self { Self::Desktop => Self::Laptop, Self::Laptop => Self::Desktop } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProfileMode { #[default] Auto, Desktop, Laptop }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentId { Cpu, Ram, Gpu, Storage, Battery, BoardPowerOs, NetworkDisplayIo }

impl ComponentId {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Gpu => "GPU",
            Self::Storage => lang.tr("Storage", "O cung"),
            Self::Battery => lang.tr("Battery & Charger", "Pin & Sac"),
            Self::BoardPowerOs => lang.tr("Board, Power & OS", "Main, Nguon & OS"),
            Self::NetworkDisplayIo => lang.tr("Network, Display & I/O", "Mang, Man hinh & I/O"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckStatus { Pass, Warn, Fail, Info }

impl CheckStatus {
    pub fn label(self) -> &'static str {
        match self { Self::Pass => "PASS", Self::Warn => "WARN", Self::Fail => "FAIL", Self::Info => "INFO" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity { Warning, Critical }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RamStick {
    pub slot: String,
    pub manufacturer: String,
    pub part_number: String,
    pub capacity_gb: f64,
    pub speed_mhz: Option<u32>,
    pub configured_mhz: Option<u32>,
    pub memory_type: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemorySummary {
    pub used_gb: Option<f64>,
    pub used_pct: Option<f64>,
    pub swap_total_mb: Option<u64>,
    pub swap_used_mb: Option<u64>,
    pub channel_mode: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    pub vram_mb: Option<u64>,
    pub driver_version: String,
    pub driver_date: Option<String>,
    pub error_code: u32,
    pub status: String,
    pub temperature_c: Option<i32>,
    pub utilization_pct: Option<u8>,
    pub power_watts: Option<f64>,
    pub pcie_info: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DisplayPanel {
    pub name: String,
    pub manufacturer_code: String,
    pub product_code: String,
    pub manufacture_year: Option<u16>,
    pub resolution: String,
    pub refresh_rate_hz: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpecsForensics {
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub hostname: String,
    pub manufacturer: String,
    pub model: String,
    pub serial_number: String,
    pub bios_version: String,
    pub bios_year: Option<u16>,
    pub is_portable_chassis: Option<bool>,
    pub cpu_model: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub cpu_base_mhz: Option<u32>,
    pub cpu_l2_kb: Option<u32>,
    pub cpu_l3_kb: Option<u32>,
    pub cpu_load_pct: Option<u8>,
    pub cpu_temp_c: Option<i32>,
    pub virtualization_enabled: Option<bool>,
    pub total_ram_gb: f64,
    pub ram_slots_total: Option<u32>,
    pub ram_sticks: Vec<RamStick>,
    pub memory: MemorySummary,
    pub gpus: Vec<GpuInfo>,
    pub gpu_tdr_reset_count_30d: u32,
    pub displays: Vec<DisplayPanel>,
    pub uptime_hours: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SecurityForensics {
    pub mdm_enrolled: Option<bool>,
    pub mdm_details: String,
    pub hosts_mdm_bypass_domains: Vec<String>,
    pub autopilot_or_domain_joined: Option<bool>,
    pub computrace_active: Option<bool>,
    pub bitlocker_or_filevault: String,
    pub tpm_or_sip: String,
    pub secure_boot: String,
    pub find_my_or_activation_lock: Option<bool>,
    pub license_status: String,
    pub kms_crack_suspected: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryForensics {
    pub present: bool,
    pub capacity_unit: String,
    pub design_capacity_mwh: Option<u64>,
    pub full_charge_capacity_mwh: Option<u64>,
    pub health_pct: Option<f64>,
    pub cycle_count: Option<u32>,
    pub charge_pct: Option<u8>,
    pub is_charging: Option<bool>,
    pub voltage_mv: Option<u32>,
    pub power_watts: Option<f64>,
    pub adapter_watts: Option<u32>,
    pub status_text: String,
}

impl BatteryForensics {
    pub fn unit_label(&self) -> &str {
        if self.capacity_unit.is_empty() { "mWh" } else { &self.capacity_unit }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageDisk {
    pub model: String,
    pub bus_type: String,
    pub media_type: String,
    pub size_gb: f64,
    pub smart_status: String,
    pub wear_pct: Option<u8>,
    pub available_spare_pct: Option<u8>,
    pub temperature_c: Option<i32>,
    pub power_on_hours: Option<u64>,
    pub tbw_tb: Option<f64>,
    pub read_errors: Option<u64>,
    pub write_errors: Option<u64>,
    pub media_errors: Option<u64>,
    pub unsafe_shutdowns: Option<u64>,
    pub source: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VolumeInfo {
    pub mount: String,
    pub label: String,
    pub fs: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub free_pct: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StabilityForensics {
    pub os_install_date: Option<String>,
    pub os_install_age_days: Option<u64>,
    pub kernel_power_41_count: u32,
    pub bugcheck_bsod_count: u32,
    pub minidump_count: u32,
    pub whea_hardware_error_count: u32,
    pub mac_panic_count: u32,
    pub recent_crash_summaries: Vec<String>,
    pub log_access_limited: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProblemDevice {
    pub name: String,
    pub error_code: u32,
    pub device_class: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PeripheralForensics {
    pub problem_devices: Vec<ProblemDevice>,
    pub wifi_adapter: String,
    pub wifi_rssi_dbm: Option<i32>,
    pub wifi_signal_pct: Option<u8>,
    pub wifi_link_mbps: Option<u32>,
    pub bluetooth_present: Option<bool>,
    pub camera_names: Vec<String>,
    pub audio_devices: Vec<String>,
    pub biometric_devices: Vec<String>,
    pub usb_device_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuBenchResult {
    pub duration_secs: u64,
    pub threads: usize,
    pub single_core_kops: f64,
    pub multi_boost_kops: f64,
    pub multi_sustained_kops: f64,
    pub throttle_drop_pct: f64,
    pub battery_before_pct: Option<u8>,
    pub battery_after_pct: Option<u8>,
    pub voltage_before_mv: Option<u32>,
    pub voltage_after_mv: Option<u32>,
    pub unplugged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RamBenchResult {
    pub tested_mb: usize,
    pub patterns_run: u8,
    pub bit_errors: u64,
    pub bandwidth_gb_s: f64,
    pub latency_ns: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskBenchResult {
    pub file_size_mb: u64,
    pub seq_write_mb_s: f64,
    pub seq_read_mb_s: f64,
    pub rand4k_read_iops: f64,
    pub rand4k_write_iops: f64,
    pub rand4k_latency_us: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActiveBenchSuite {
    pub cpu: Option<CpuBenchResult>,
    pub ram: Option<RamBenchResult>,
    pub disk: Option<DiskBenchResult>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RawSystemSnapshot {
    pub collected_at_utc: String,
    pub os_family: String,
    pub is_admin: bool,
    pub smartctl_available: bool,
    pub notes: Vec<String>,
    pub specs: SpecsForensics,
    pub security: SecurityForensics,
    pub battery: BatteryForensics,
    pub disks: Vec<StorageDisk>,
    pub volumes: Vec<VolumeInfo>,
    pub trim_enabled: Option<bool>,
    pub stability: StabilityForensics,
    pub peripherals: PeripheralForensics,
}

impl RawSystemSnapshot {
    pub fn detect_device_kind(&self) -> DeviceKind {
        match self.specs.is_portable_chassis {
            Some(true) => DeviceKind::Laptop,
            Some(false) => DeviceKind::Desktop,
            None if self.battery.present => DeviceKind::Laptop,
            None => DeviceKind::Desktop,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthAlert {
    pub severity: Severity,
    pub component: ComponentId,
    pub category: String,
    pub title: String,
    pub detail: String,
    pub action_tip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentReport {
    pub id: ComponentId,
    pub name: String,
    pub health_pct: u8,
    pub weight: u8,
    pub status: CheckStatus,
    pub headline: String,
    pub metrics: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditReport {
    pub tool_version: String,
    pub device_kind: DeviceKind,
    pub lang: Lang,
    pub snapshot: RawSystemSnapshot,
    pub health_pct: u8,
    pub components: Vec<ComponentReport>,
    pub alerts: Vec<HealthAlert>,
    pub recommendations: Vec<String>,
    pub benchmarks: ActiveBenchSuite,
    pub sha256_fingerprint: String,
}
