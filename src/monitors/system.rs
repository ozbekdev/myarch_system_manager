use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::models::{
    CpuStats, DiskIoStats, DiskMountInfo, MemoryStats, NetworkInterfaceStats, ProcessInfo,
    SystemInfo, SystemSnapshot, ThermalSensor,
};

#[derive(Clone, Copy, Default)]
struct RawCpuTicks {
    active: u64,
    total: u64,
}

pub struct SystemMonitor {
    pub info: SystemInfo,
    page_size_kb: u64,
    prev_total_cpu: RawCpuTicks,
    prev_per_core: Vec<RawCpuTicks>,
    prev_proc_ticks: HashMap<u32, u64>,
    prev_net: HashMap<String, (u64, u64)>,
    prev_disk_io: HashMap<String, (u64, u64)>,
    last_sample_time: Instant,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        let page_size_kb = if page_size > 0 {
            (page_size as u64) / 1024
        } else {
            4
        };

        let (prev_total_cpu, prev_per_core) = read_raw_cpu_ticks();
        let info = read_system_info(prev_per_core.len());

        Self {
            info,
            page_size_kb,
            prev_total_cpu,
            prev_per_core,
            prev_proc_ticks: read_raw_proc_ticks(),
            prev_net: read_raw_net(),
            prev_disk_io: read_raw_disk_io(),
            last_sample_time: Instant::now(),
        }
    }

    pub fn sample(&mut self) -> SystemSnapshot {
        let now = Instant::now();
        let dt = now.duration_since(self.last_sample_time).as_secs_f64().max(0.05);
        self.last_sample_time = now;

        // CPU
        let (curr_total, curr_cores) = read_raw_cpu_ticks();
        let delta_total = curr_total.total.saturating_sub(self.prev_total_cpu.total);
        let delta_active = curr_total.active.saturating_sub(self.prev_total_cpu.active);
        let total_percent = if delta_total > 0 {
            ((delta_active as f64 / delta_total as f64) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };

        let mut per_core_percent = Vec::with_capacity(curr_cores.len());
        for (i, curr) in curr_cores.iter().enumerate() {
            let prev = self.prev_per_core.get(i).copied().unwrap_or_default();
            let dt_core = curr.total.saturating_sub(prev.total);
            let da_core = curr.active.saturating_sub(prev.active);
            let pct = if dt_core > 0 {
                ((da_core as f64 / dt_core as f64) * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            };
            per_core_percent.push(pct);
        }
        self.prev_total_cpu = curr_total;
        self.prev_per_core = curr_cores;

        // Network interfaces
        let curr_net = read_raw_net();
        let mut net_interfaces = Vec::with_capacity(curr_net.len());
        let mut total_rx_per_sec = 0.0;
        let mut total_tx_per_sec = 0.0;
        for (name, (rx, tx)) in &curr_net {
            let (prev_rx, prev_tx) = self.prev_net.get(name).copied().unwrap_or((*rx, *tx));
            let rx_rate = rx.saturating_sub(prev_rx) as f64 / dt;
            let tx_rate = tx.saturating_sub(prev_tx) as f64 / dt;
            if name != "lo" {
                total_rx_per_sec += rx_rate;
                total_tx_per_sec += tx_rate;
            }
            net_interfaces.push(NetworkInterfaceStats {
                name: name.clone(),
                rx_bytes_total: *rx,
                tx_bytes_total: *tx,
                rx_bytes_per_sec: rx_rate,
                tx_bytes_per_sec: tx_rate,
            });
        }
        net_interfaces.sort_by(|a, b| a.name.cmp(&b.name));
        self.prev_net = curr_net;

        // Disks & Disk I/O
        let disks = read_disk_mounts();
        let curr_disk_io = read_raw_disk_io();
        let mut disk_io = Vec::with_capacity(curr_disk_io.len());
        for (dev, (r_sec, w_sec)) in &curr_disk_io {
            let (pr, pw) = self.prev_disk_io.get(dev).copied().unwrap_or((*r_sec, *w_sec));
            disk_io.push(DiskIoStats {
                device: dev.clone(),
                read_bytes_per_sec: (r_sec.saturating_sub(pr) as f64 * 512.0) / dt,
                write_bytes_per_sec: (w_sec.saturating_sub(pw) as f64 * 512.0) / dt,
            });
        }
        disk_io.sort_by(|a, b| a.device.cmp(&b.device));
        self.prev_disk_io = curr_disk_io;

        // Processes
        let (processes, new_proc_ticks) =
            read_processes(&self.prev_proc_ticks, delta_total, self.page_size_kb);
        self.prev_proc_ticks = new_proc_ticks;

        SystemSnapshot {
            cpu: CpuStats {
                total_percent,
                per_core_percent,
            },
            memory: read_memory_stats(),
            load_avg: read_load_avg(),
            uptime_secs: read_uptime(),
            net_interfaces,
            total_rx_per_sec,
            total_tx_per_sec,
            disks,
            disk_io,
            thermals: read_thermals(),
            processes,
        }
    }
}

pub fn send_signal(pid: u32, signal: i32) -> Result<(), String> {
    let res = unsafe { libc::kill(pid as libc::pid_t, signal) };
    if res == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

fn read_system_info(core_count: usize) -> SystemInfo {
    let hostname = fs::read_to_string("/proc/sys/kernel/hostname")
        .unwrap_or_else(|_| "unknown".to_string())
        .trim()
        .to_string();

    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .unwrap_or_else(|_| "unknown".to_string())
        .trim()
        .to_string();

    let os_name = fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                line.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "Linux".to_string());

    let cpu_model = fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|content| {
            content.lines().find_map(|line| {
                if line.starts_with("model name") || line.starts_with("Hardware") {
                    line.split(':').nth(1).map(|s| s.trim().to_string())
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| "Unknown CPU".to_string());

    SystemInfo {
        hostname,
        os_name,
        kernel,
        cpu_model,
        architecture: std::env::consts::ARCH.to_string(),
        core_count,
    }
}

fn parse_cpu_line(line: &str) -> Option<RawCpuTicks> {
    let mut parts = line.split_whitespace();
    let _label = parts.next()?;
    let mut total = 0u64;
    let mut idle = 0u64;
    let mut count = 0usize;

    for (idx, tok) in parts.enumerate().take(8) {
        let v = tok.parse::<u64>().ok()?;
        total += v;
        if idx == 3 || idx == 4 {
            idle += v;
        }
        count += 1;
    }
    if count < 4 {
        return None;
    }
    Some(RawCpuTicks {
        active: total.saturating_sub(idle),
        total,
    })
}

fn read_raw_cpu_ticks() -> (RawCpuTicks, Vec<RawCpuTicks>) {
    let Ok(content) = fs::read_to_string("/proc/stat") else {
        return (RawCpuTicks::default(), Vec::new());
    };

    let mut total_cpu = RawCpuTicks::default();
    let mut cores = Vec::new();
    for line in content.lines() {
        if line.starts_with("cpu ") {
            if let Some(ticks) = parse_cpu_line(line) {
                total_cpu = ticks;
            }
        } else if line.starts_with("cpu") {
            if let Some(ticks) = parse_cpu_line(line) {
                cores.push(ticks);
            }
        } else {
            break;
        }
    }
    (total_cpu, cores)
}

fn read_memory_stats() -> MemoryStats {
    let Ok(content) = fs::read_to_string("/proc/meminfo") else {
        return MemoryStats::default();
    };

    let mut total_kb = 0;
    let mut available_kb = 0;
    let mut free_kb = 0;
    let mut buffers_kb = 0;
    let mut cached_kb = 0;
    let mut swap_total_kb = 0;
    let mut swap_free_kb = 0;

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let val = parts.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        match key {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => available_kb = val,
            "MemFree:" => free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            "SwapTotal:" => swap_total_kb = val,
            "SwapFree:" => swap_free_kb = val,
            _ => {}
        }
    }

    if available_kb == 0 && total_kb > 0 {
        available_kb = free_kb + buffers_kb + cached_kb;
    }

    MemoryStats {
        total_kb,
        used_kb: total_kb.saturating_sub(available_kb),
        available_kb,
        cached_kb: cached_kb + buffers_kb,
        swap_total_kb,
        swap_used_kb: swap_total_kb.saturating_sub(swap_free_kb),
    }
}

fn read_load_avg() -> (f64, f64, f64) {
    let content = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut parts = content.split_whitespace();
    let l1 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let l5 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let l15 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    (l1, l5, l15)
}

fn read_uptime() -> u64 {
    fs::read_to_string("/proc/uptime")
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .map(|v| v as u64)
        .unwrap_or(0)
}

fn read_raw_net() -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/proc/net/dev") else {
        return map;
    };

    for line in content.lines().skip(2) {
        if let Some((iface_part, stats_part)) = line.split_once(':') {
            let mut cols = stats_part.split_whitespace();
            let rx = cols.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let tx = cols.nth(7).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            map.insert(iface_part.trim().to_string(), (rx, tx));
        }
    }
    map
}

fn read_disk_mounts() -> Vec<DiskMountInfo> {
    let mut disks = Vec::new();
    let mut seen_devices = HashSet::new();
    let Ok(content) = fs::read_to_string("/proc/mounts") else {
        return disks;
    };

    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let (Some(device), Some(mount_point), Some(fs_type)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };

        if !device.starts_with("/dev/") || device.contains("loop") {
            continue;
        }
        if !seen_devices.insert(device.to_string()) {
            continue;
        }

        let Ok(c_path) = CString::new(mount_point) else {
            continue;
        };
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) } == 0 && stat.f_blocks > 0 {
            let frsize = stat.f_frsize as u64;
            let total_bytes = (stat.f_blocks as u64).saturating_mul(frsize);
            let free_bytes = (stat.f_bfree as u64).saturating_mul(frsize);
            let available_bytes = (stat.f_bavail as u64).saturating_mul(frsize);
            disks.push(DiskMountInfo {
                device: device.to_string(),
                mount_point: mount_point.to_string(),
                fs_type: fs_type.to_string(),
                total_bytes,
                used_bytes: total_bytes.saturating_sub(free_bytes),
                available_bytes,
            });
        }
    }

    disks.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
    disks
}

fn read_raw_disk_io() -> HashMap<String, (u64, u64)> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string("/proc/diskstats") else {
        return map;
    };

    let sys_block = Path::new("/sys/block");
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(dev) = parts.nth(2) else { continue };
        if dev.starts_with("loop") || !sys_block.join(dev).exists() {
            continue;
        }
        let sectors_read = parts.nth(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let sectors_written = parts.nth(3).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        map.insert(dev.to_string(), (sectors_read, sectors_written));
    }
    map
}

fn read_thermals() -> Vec<ThermalSensor> {
    let mut sensors = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if !name_str.starts_with("thermal_zone") {
                continue;
            }
            let path = entry.path();
            if let Ok(temp_str) = fs::read_to_string(path.join("temp")) {
                if let Ok(millideg) = temp_str.trim().parse::<f64>() {
                    let label = fs::read_to_string(path.join("type"))
                        .unwrap_or_else(|_| name_str.into_owned())
                        .trim()
                        .to_string();
                    sensors.push(ThermalSensor {
                        label,
                        temp_celsius: millideg / 1000.0,
                    });
                }
            }
        }
    }
    sensors.sort_by(|a, b| a.label.cmp(&b.label));
    sensors
}

fn read_raw_proc_ticks() -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return map;
    };

    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if let Ok(stat) = fs::read_to_string(entry.path().join("stat")) {
            if let Some(rparen) = stat.rfind(')') {
                let mut rest = stat[rparen + 1..].split_whitespace();
                let utime = rest.nth(11).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                let stime = rest.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
                map.insert(pid, utime + stime);
            }
        }
    }
    map
}

fn read_processes(
    prev_ticks: &HashMap<u32, u64>,
    delta_total_cpu: u64,
    page_size_kb: u64,
) -> (Vec<ProcessInfo>, HashMap<u32, u64>) {
    let cap = prev_ticks.len().max(64);
    let mut procs = Vec::with_capacity(cap);
    let mut new_ticks = HashMap::with_capacity(cap);

    let Ok(entries) = fs::read_dir("/proc") else {
        return (procs, new_ticks);
    };

    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };

        let path = entry.path();
        let Ok(stat) = fs::read_to_string(path.join("stat")) else {
            continue;
        };

        let Some(lparen) = stat.find('(') else { continue };
        let Some(rparen) = stat.rfind(')').filter(|&i| i > lparen) else {
            continue;
        };

        let name = stat[lparen + 1..rparen].to_string();
        let mut rest = stat[rparen + 1..].split_whitespace();

        let state = rest.next().and_then(|s| s.chars().next()).unwrap_or('?');
        let utime = rest.nth(10).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let stime = rest.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let threads = rest.nth(4).and_then(|s| s.parse::<u64>().ok()).unwrap_or(1);
        let rss_pages = rest.nth(3).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);

        let total_proc_ticks = utime + stime;
        new_ticks.insert(pid, total_proc_ticks);

        let cpu_percent = if delta_total_cpu > 0 {
            prev_ticks
                .get(&pid)
                .map(|&prev| {
                    let dp = total_proc_ticks.saturating_sub(prev);
                    ((dp as f64 / delta_total_cpu as f64) * 100.0).clamp(0.0, 100.0)
                })
                .unwrap_or(0.0)
        } else {
            0.0
        };

        let cmdline = fs::read(path.join("cmdline"))
            .ok()
            .filter(|b| !b.is_empty())
            .map(|bytes| {
                bytes
                    .split(|&b| b == 0)
                    .filter(|part| !part.is_empty())
                    .map(|part| String::from_utf8_lossy(part).into_owned())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.clone());

        procs.push(ProcessInfo {
            pid,
            name,
            cmdline,
            state,
            cpu_percent,
            memory_kb: rss_pages.saturating_mul(page_size_kb),
            threads,
        });
    }

    (procs, new_ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_monitor_sample() {
        let mut mon = SystemMonitor::new();
        assert!(mon.info.core_count >= 1);
        assert!(!mon.info.kernel.is_empty());

        let snap = mon.sample();
        assert_eq!(snap.cpu.per_core_percent.len(), mon.info.core_count);
        assert!(snap.memory.total_kb > 0);
        assert!(!snap.processes.is_empty());
    }
}
