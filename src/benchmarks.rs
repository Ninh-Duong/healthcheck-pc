use crate::models::{CpuBenchResult, DiskBenchResult, RamBenchResult};
use crate::platform;
use std::fs::{File, OpenOptions};
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DISK_CHUNK_BYTES: usize = 4 * 1024 * 1024;
const RAND_BLOCK: usize = 4096;
const RAND_OPS: usize = 1200;

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}

#[inline]
fn cpu_burn_batch(mut x: u64) -> u64 {
    for _ in 0..4096 {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        x ^= x.rotate_left(17) ^ (x >> 13);
    }
    black_box(x)
}

pub fn compute_throttle_drop_pct(samples: &[f64]) -> (f64, f64, f64) {
    if samples.is_empty() { return (0.0, 0.0, 0.0); }
    let start = usize::from(samples.len() > 5);
    let boost_slice = &samples[start..(start + 3).min(samples.len())];
    let boost = boost_slice.iter().sum::<f64>() / boost_slice.len().max(1) as f64;
    let tail = &samples[samples.len().saturating_sub(3)..];
    let sustained = tail.iter().sum::<f64>() / tail.len().max(1) as f64;
    let drop_pct = if boost > 0.0 { ((boost - sustained) / boost * 100.0).max(0.0) } else { 0.0 };
    (boost, sustained, drop_pct)
}

fn measure_single_core_kops(secs: u64) -> f64 {
    let start = Instant::now();
    let (mut ops, mut seed) = (0u64, 0xCAFE_BABE_1234_5678u64);
    while start.elapsed() < Duration::from_secs(secs) {
        seed = cpu_burn_batch(seed);
        ops += 4096;
    }
    (ops as f64 / start.elapsed().as_secs_f64().max(0.001)) / 1000.0
}

fn measure_multi_core_samples<F>(threads: usize, multi_secs: u64, total_secs: u64, on_tick: &mut F) -> Vec<f64>
where
    F: FnMut(u64, u64, f64),
{
    let running = Arc::new(AtomicBool::new(true));
    let total_ops = Arc::new(AtomicU64::new(0));
    let handles: Vec<_> = (0..threads).map(|tid| {
        let (r, o) = (Arc::clone(&running), Arc::clone(&total_ops));
        thread::spawn(move || {
            let mut s = 0x9E37_79B9_7F4A_7C15u64 ^ ((tid as u64 + 1) << 32);
            while r.load(Ordering::Relaxed) { s = cpu_burn_batch(s); o.fetch_add(4096, Ordering::Relaxed); }
            black_box(s);
        })
    }).collect();

    let mut samples = Vec::with_capacity(multi_secs as usize);
    let mut prev = 0u64;
    for sec in 1..=multi_secs {
        let t0 = Instant::now();
        thread::sleep(Duration::from_secs(1));
        let now = total_ops.load(Ordering::Relaxed);
        let kops = ((now.saturating_sub(prev)) as f64 / t0.elapsed().as_secs_f64().max(0.001)) / 1000.0;
        prev = now;
        samples.push(kops);
        on_tick(sec + 2, total_secs, kops);
    }
    running.store(false, Ordering::Relaxed);
    for h in handles { let _ = h.join(); }
    samples
}

/// CPU active diagnostic: 2s Single-Core benchmark + Multi-Core all-thread thermal/power throttling run.
pub fn run_cpu_bench<F>(multi_secs: u64, mut on_tick: F) -> CpuBenchResult
where
    F: FnMut(u64, u64, f64),
{
    let multi_secs = multi_secs.max(3);
    let total_secs = multi_secs + 2;
    let (bat_before, volt_before, chg_before) = platform::sample_battery_quick();
    let threads = thread::available_parallelism().map(|n| n.get()).unwrap_or(4);

    let single_core_kops = measure_single_core_kops(2);
    on_tick(2, total_secs, single_core_kops);
    let samples = measure_multi_core_samples(threads, multi_secs, total_secs, &mut on_tick);

    let (bat_after, volt_after, chg_after) = platform::sample_battery_quick();
    let (multi_boost_kops, multi_sustained_kops, throttle_drop_pct) = compute_throttle_drop_pct(&samples);
    CpuBenchResult {
        duration_secs: total_secs, threads, single_core_kops, multi_boost_kops, multi_sustained_kops, throttle_drop_pct,
        battery_before_pct: bat_before, battery_after_pct: bat_after,
        voltage_before_mv: volt_before, voltage_after_mv: volt_after,
        unplugged: chg_before == Some(false) || chg_after == Some(false),
    }
}

/// Checks a memory slice across 4 classic integrity patterns: Walking 1s/0s, Moving Inversions, Address, Random XOR.
pub fn verify_ram_4_patterns(buf: &mut [u64]) -> u64 {
    let mut errs = 0u64;
    for (i, slot) in buf.iter_mut().enumerate() { *slot = 1u64 << (i & 63); }
    errs += buf.iter().enumerate().filter(|&(i, &v)| v != (1u64 << (i & 63))).count() as u64;

    for (i, slot) in buf.iter_mut().enumerate() { *slot = 0xAAAA_5555_AAAA_5555u64 ^ (i as u64); }
    for (i, slot) in buf.iter_mut().enumerate() {
        let exp = 0xAAAA_5555_AAAA_5555u64 ^ (i as u64);
        if *slot != exp { errs += 1; }
        *slot = !exp;
    }
    errs += buf.iter().enumerate().filter(|&(i, &v)| v != !(0xAAAA_5555_AAAA_5555u64 ^ (i as u64))).count() as u64;

    for (i, slot) in buf.iter_mut().enumerate() { *slot = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
    errs += buf.iter().enumerate().filter(|&(i, &v)| v != (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)).count() as u64;

    let mut rng = 0x1234_5678_9ABC_DEF0u64;
    for slot in buf.iter_mut() { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; *slot = rng; }
    let mut check = 0x1234_5678_9ABC_DEF0u64;
    for &val in buf.iter() { check ^= check << 13; check ^= check >> 7; check ^= check << 17; if val != check { errs += 1; } }
    errs
}

fn run_ram_integrity_mt(threads: usize, words_per_thread: usize) -> u64 {
    let bit_errors = Arc::new(AtomicU64::new(0));
    thread::scope(|s| {
        for _ in 0..threads {
            let e = Arc::clone(&bit_errors);
            s.spawn(move || {
                let mut buf = vec![0u64; words_per_thread];
                e.fetch_add(verify_ram_4_patterns(&mut buf), Ordering::Relaxed);
            });
        }
    });
    bit_errors.load(Ordering::Relaxed)
}

fn measure_ram_bandwidth(threads: usize, size_mb: usize) -> f64 {
    let bw_per_thread = ((size_mb.min(256) * 1024 * 1024) / 2 / threads).max(65_536);
    let total_copied = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    thread::scope(|s| {
        for t in 0..threads {
            let c = Arc::clone(&total_copied);
            s.spawn(move || {
                let src = vec![(t as u8).wrapping_add(0x5A); bw_per_thread];
                let mut dst = vec![0u8; bw_per_thread];
                for _ in 0..4 {
                    dst.copy_from_slice(&src);
                    black_box(dst[0]);
                    c.fetch_add((bw_per_thread * 2) as u64, Ordering::Relaxed);
                }
            });
        }
    });
    (total_copied.load(Ordering::Relaxed) as f64 / 1_000_000_000.0) / start.elapsed().as_secs_f64().max(0.000_1)
}

fn measure_ram_latency(total_words: usize) -> f64 {
    // 32MB pointer array exceeds typical L3 cache to measure DRAM random latency via Sattolo single-cycle permutation.
    let n = (32 * 1024 * 1024 / 8).min(total_words);
    let mut ring = vec![0usize; n];
    let mut idxs: Vec<usize> = (0..n).collect();
    let mut seed: u64 = 0xDEAD_BEEF_CAFE_BABE;
    for i in (1..n).rev() {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        idxs.swap(i, (seed as usize) % i);
    }
    for i in 0..n { ring[idxs[i]] = idxs[(i + 1) % n]; }
    let (hops, mut cur) = (1_500_000usize, 0usize);
    let start = Instant::now();
    for _ in 0..hops { cur = ring[cur]; }
    black_box(cur);
    (start.elapsed().as_nanos() as f64) / (hops as f64)
}

/// RAM active diagnostic: 4-pattern multi-threaded integrity test + Memory Bandwidth (GB/s) + Pointer-Chasing Latency (ns).
pub fn run_ram_bench<F>(size_mb: usize, mut on_stage: F) -> RamBenchResult
where
    F: FnMut(&str),
{
    let size_mb = size_mb.max(16);
    let threads = thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
    let total_words = (size_mb * 1024 * 1024) / 8;
    let words_per_thread = (total_words / threads).max(1024);

    on_stage("1/3 4-Pattern Bit Integrity (Walking, Moving Inv, Address, XOR)...");
    let bit_errors = run_ram_integrity_mt(threads, words_per_thread);
    on_stage("2/3 Measuring Multi-Thread Memory Bandwidth (GB/s)...");
    let bandwidth_gb_s = measure_ram_bandwidth(threads, size_mb);
    on_stage("3/3 Measuring Pointer-Chasing Latency (ns)...");
    let latency_ns = measure_ram_latency(total_words);

    RamBenchResult { tested_mb: size_mb, patterns_run: 4, bit_errors, bandwidth_gb_s, latency_ns }
}

fn open_temp_bench_file() -> Result<(TempFileGuard, File), String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let guard = TempFileGuard(std::env::temp_dir().join(format!("healthcheck_pc_disk_{}_{nanos}.tmp", std::process::id())));
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x0400_0000); // FILE_FLAG_DELETE_ON_CLOSE
    }
    let file = opts.open(&guard.0).map_err(|e| format!("Cannot create temp disk bench file: {e}"))?;
    #[cfg(unix)]
    let _ = std::fs::remove_file(&guard.0);
    Ok((guard, file))
}

fn bench_seq_write_read(file: &mut File, size_mb: u64, total_bytes: u64) -> Result<(f64, f64), String> {
    let mut chunk = vec![0u8; DISK_CHUNK_BYTES];
    let mut seed: u32 = 0x1357_9BDF;
    for b in &mut chunk { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); *b = (seed >> 24) as u8; }

    let w_start = Instant::now();
    let mut rem = total_bytes;
    while rem > 0 {
        let n = rem.min(DISK_CHUNK_BYTES as u64) as usize;
        file.write_all(&chunk[..n]).map_err(|e| format!("Seq write failed: {e}"))?;
        rem -= n as u64;
    }
    file.sync_all().map_err(|e| format!("Disk sync failed: {e}"))?;
    let seq_write = (size_mb as f64) / w_start.elapsed().as_secs_f64().max(0.000_001);

    // ponytail: buffered OS read; use NO_BUFFERING/F_NOCACHE for uncached NAND read.
    file.seek(SeekFrom::Start(0)).map_err(|e| format!("Seek failed: {e}"))?;
    let r_start = Instant::now();
    let mut csum = 0u64;
    loop {
        let n = file.read(&mut chunk).map_err(|e| format!("Seq read failed: {e}"))?;
        if n == 0 { break; }
        csum = csum.wrapping_add(chunk[0] as u64);
    }
    black_box(csum);
    Ok((seq_write, (size_mb as f64) / r_start.elapsed().as_secs_f64().max(0.000_001)))
}

fn bench_rand4k_iops(file: &mut File, total_bytes: u64) -> Result<(f64, f64, f64), String> {
    let max_blocks = (total_bytes / RAND_BLOCK as u64).max(1);
    let ops = RAND_OPS.min((max_blocks as usize).saturating_mul(2).max(64));
    let (mut blk, mut rng, mut csum) = (vec![0xA5u8; RAND_BLOCK], 0x55AA_1234_9876_FEDCu64, 0u64);

    let rr_start = Instant::now();
    for _ in 0..ops {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        file.seek(SeekFrom::Start((rng % max_blocks) * RAND_BLOCK as u64)).map_err(|e| format!("Rand4K seek failed: {e}"))?;
        let _ = file.read_exact(&mut blk);
        csum = csum.wrapping_add(blk[0] as u64);
    }
    let rr_secs = rr_start.elapsed().as_secs_f64().max(0.000_001);

    let rw_start = Instant::now();
    for i in 0..ops {
        rng = rng.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        blk[0] = (i & 0xFF) as u8;
        file.seek(SeekFrom::Start((rng % max_blocks) * RAND_BLOCK as u64)).map_err(|e| format!("Rand4K write seek failed: {e}"))?;
        file.write_all(&blk).map_err(|e| format!("Rand4K write failed: {e}"))?;
    }
    let _ = file.sync_data();
    let rw_secs = rw_start.elapsed().as_secs_f64().max(0.000_001);
    black_box(csum);
    Ok(((ops as f64) / rr_secs, (ops as f64) / rw_secs, ((rr_secs + rw_secs) * 1_000_000.0) / ((ops * 2) as f64)))
}

/// Storage active diagnostic: Sequential Write/Read (MB/s) + Random 4K Read/Write (IOPS & Latency us).
pub fn run_disk_bench(size_mb: u64) -> Result<DiskBenchResult, String> {
    if size_mb == 0 { return Err("Test file size must be >= 1 MB".into()); }
    let total_bytes = size_mb.checked_mul(1024 * 1024).ok_or("Test file size overflow")?;
    let (guard, mut file) = open_temp_bench_file()?;
    let (seq_write_mb_s, seq_read_mb_s) = bench_seq_write_read(&mut file, size_mb, total_bytes)?;
    let (rand4k_read_iops, rand4k_write_iops, rand4k_latency_us) = bench_rand4k_iops(&mut file, total_bytes)?;
    drop(file);
    drop(guard);
    Ok(DiskBenchResult { file_size_mb: size_mb, seq_write_mb_s, seq_read_mb_s, rand4k_read_iops, rand4k_write_iops, rand4k_latency_us })
}

#[cfg(test)]
mod tests {
    use super::{compute_throttle_drop_pct, run_disk_bench, run_ram_bench, verify_ram_4_patterns};

    #[test]
    fn throttle_calculation_skips_warmup_and_clamps() {
        let (boost, sust, drop) = compute_throttle_drop_pct(&[50.0, 100.0, 100.0, 100.0, 70.0, 70.0, 70.0]);
        assert!((boost - 100.0).abs() < 0.01 && (sust - 70.0).abs() < 0.01 && (drop - 30.0).abs() < 0.01);
        assert_eq!(compute_throttle_drop_pct(&[100.0, 120.0, 130.0]).2, 0.0);
    }

    #[test]
    fn ram_4_pattern_and_bench_pass_with_zero_errors() {
        let mut buf = vec![0u64; 4096];
        assert_eq!(verify_ram_4_patterns(&mut buf), 0);
        let res = run_ram_bench(16, |_| {});
        assert_eq!((res.patterns_run, res.bit_errors), (4, 0));
        assert!(res.bandwidth_gb_s > 0.0 && res.latency_ns > 0.0);
    }

    #[test]
    fn disk_bench_measures_seq_and_rand4k_and_cleans_up() {
        let res = run_disk_bench(2).expect("2MB disk bench should succeed");
        assert!(res.seq_write_mb_s > 0.0 && res.seq_read_mb_s > 0.0);
        assert!(res.rand4k_read_iops > 0.0 && res.rand4k_write_iops > 0.0 && res.rand4k_latency_us > 0.0);
    }
}
