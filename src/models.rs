#[derive(Clone, Debug)]
pub struct SystemInfo {
    pub hostname: String,
    pub os_name: String,
    pub kernel: String,
    pub cpu_model: String,
    pub architecture: String,
    pub core_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CpuStats {
    pub total_percent: f64,
    pub per_core_percent: Vec<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryStats {
    pub total_kb: u64,
    pub used_kb: u64,
    pub available_kb: u64,
    pub cached_kb: u64,
    pub swap_total_kb: u64,
    pub swap_used_kb: u64,
}

impl MemoryStats {
    pub fn used_percent(&self) -> f64 {
        if self.total_kb == 0 {
            0.0
        } else {
            (self.used_kb as f64 / self.total_kb as f64) * 100.0
        }
    }

    pub fn swap_percent(&self) -> f64 {
        if self.swap_total_kb == 0 {
            0.0
        } else {
            (self.swap_used_kb as f64 / self.swap_total_kb as f64) * 100.0
        }
    }
}

#[derive(Clone, Debug)]
pub struct NetworkInterfaceStats {
    pub name: String,
    pub rx_bytes_total: u64,
    pub tx_bytes_total: u64,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
}

#[derive(Clone, Debug)]
pub struct DiskMountInfo {
    pub device: String,
    pub mount_point: String,
    pub fs_type: String,
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
}

impl DiskMountInfo {
    pub fn used_percent(&self) -> f64 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.used_bytes as f64 / self.total_bytes as f64) * 100.0
        }
    }
}

#[derive(Clone, Debug)]
pub struct DiskIoStats {
    pub device: String,
    pub read_bytes_per_sec: f64,
    pub write_bytes_per_sec: f64,
}

#[derive(Clone, Debug)]
pub struct FolderUsage {
    pub path: std::path::PathBuf,
    pub name: String,
    pub bytes: u64,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct ThermalSensor {
    pub label: String,
    pub temp_celsius: f64,
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cmdline: String,
    pub state: char,
    pub cpu_percent: f64,
    pub memory_kb: u64,
    pub threads: u64,
}

#[derive(Clone, Debug)]
pub struct SystemSnapshot {
    pub cpu: CpuStats,
    pub memory: MemoryStats,
    pub load_avg: (f64, f64, f64),
    pub uptime_secs: u64,
    pub net_interfaces: Vec<NetworkInterfaceStats>,
    pub total_rx_per_sec: f64,
    pub total_tx_per_sec: f64,
    pub disks: Vec<DiskMountInfo>,
    pub disk_io: Vec<DiskIoStats>,
    pub thermals: Vec<ThermalSensor>,
    pub processes: Vec<ProcessInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetLimitState {
    Unlimited,
    LimitedKbps(u64),
    Blocked,
}

impl NetLimitState {
    pub fn label(&self) -> String {
        match self {
            NetLimitState::Unlimited => "Active".to_string(),
            NetLimitState::LimitedKbps(k) => format!("Limited ({} KB/s)", k),
            NetLimitState::Blocked => "Blocked".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SocketConnection {
    pub pid: Option<u32>,
    pub process_name: String,
    pub protocol: String,
    pub local_addr: String,
    pub remote_addr: String,
    pub state: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct AppNetUsage {
    pub pid: u32,
    pub name: String,
    pub connection_count: usize,
    pub rx_bytes_total: u64,
    pub tx_bytes_total: u64,
    pub rx_bytes_per_sec: f64,
    pub tx_bytes_per_sec: f64,
    pub limit_state: NetLimitState,
}

#[derive(Clone, Debug)]
pub struct NetSnapshot {
    pub apps: Vec<AppNetUsage>,
    pub connections: Vec<SocketConnection>,
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    const TB: f64 = GB * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn format_rate(bytes_per_sec: f64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bytes_per_sec >= GB {
        format!("{:.2} GB/s", bytes_per_sec / GB)
    } else if bytes_per_sec >= MB {
        format!("{:.2} MB/s", bytes_per_sec / MB)
    } else if bytes_per_sec >= KB {
        format!("{:.1} KB/s", bytes_per_sec / KB)
    } else {
        format!("{:.0} B/s", bytes_per_sec)
    }
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    let s = secs % 60;
    if days > 0 {
        format!("{}d {}h {}m {}s", days, hours, mins, s)
    } else if hours > 0 {
        format!("{}h {}m {}s", hours, mins, s)
    } else {
        format!("{}m {}s", mins, s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_formatters() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(format_rate(1536.0), "1.5 KB/s");
        assert_eq!(format_uptime(3661), "1h 1m 1s");
    }
}
