use std::collections::HashMap;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::process::Command;
use std::time::Instant;

use crate::models::{AppNetUsage, NetLimitState, NetSnapshot, SocketConnection};

pub struct NetMonitor {
    prev_app_bytes: HashMap<u32, (u64, u64)>,
    last_sample_time: Instant,
    pub limits: HashMap<u32, NetLimitState>,
}

impl NetMonitor {
    pub fn new() -> Self {
        Self {
            prev_app_bytes: HashMap::new(),
            last_sample_time: Instant::now(),
            limits: HashMap::new(),
        }
    }

    pub fn set_limit_state(&mut self, pid: u32, state: NetLimitState) {
        if state == NetLimitState::Unlimited {
            self.limits.remove(&pid);
        } else {
            self.limits.insert(pid, state);
        }
    }

    pub fn sample(&mut self) -> NetSnapshot {
        let now = Instant::now();
        let dt = now.duration_since(self.last_sample_time).as_secs_f64().max(0.05);
        self.last_sample_time = now;

        let inode_to_proc = map_socket_inodes_to_procs();
        let ss_stats = read_ss_tcp_stats();

        let mut connections = Vec::with_capacity(128);
        parse_proc_net_file("/proc/net/tcp", "TCP", true, false, &inode_to_proc, &ss_stats, &mut connections);
        parse_proc_net_file("/proc/net/tcp6", "TCP6", true, true, &inode_to_proc, &ss_stats, &mut connections);
        parse_proc_net_file("/proc/net/udp", "UDP", false, false, &inode_to_proc, &ss_stats, &mut connections);
        parse_proc_net_file("/proc/net/udp6", "UDP6", false, true, &inode_to_proc, &ss_stats, &mut connections);

        let mut app_map: HashMap<u32, (String, usize, u64, u64)> = HashMap::new();
        for conn in &connections {
            if let Some(pid) = conn.pid {
                let entry = app_map
                    .entry(pid)
                    .or_insert_with(|| (conn.process_name.clone(), 0, 0, 0));
                entry.1 += 1;
                entry.2 = entry.2.saturating_add(conn.rx_bytes);
                entry.3 = entry.3.saturating_add(conn.tx_bytes);
            }
        }

        for ((pid, name), (rx, tx, count)) in ss_stats.by_pid {
            let entry = app_map.entry(pid).or_insert_with(|| (name, 0, 0, 0));
            if entry.2 == 0 && entry.3 == 0 {
                entry.2 = rx;
                entry.3 = tx;
            }
            if entry.1 == 0 {
                entry.1 = count;
            }
        }

        let mut apps = Vec::with_capacity(app_map.len());
        let mut new_prev = HashMap::with_capacity(app_map.len());

        for (pid, (name, conn_count, rx_total, tx_total)) in app_map {
            let (prev_rx, prev_tx) = self
                .prev_app_bytes
                .get(&pid)
                .copied()
                .unwrap_or((rx_total, tx_total));
            let rx_rate = rx_total.saturating_sub(prev_rx) as f64 / dt;
            let tx_rate = tx_total.saturating_sub(prev_tx) as f64 / dt;

            new_prev.insert(pid, (rx_total, tx_total));

            let limit_state = self
                .limits
                .get(&pid)
                .cloned()
                .unwrap_or(NetLimitState::Unlimited);

            apps.push(AppNetUsage {
                pid,
                name,
                connection_count: conn_count,
                rx_bytes_total: rx_total,
                tx_bytes_total: tx_total,
                rx_bytes_per_sec: rx_rate,
                tx_bytes_per_sec: tx_rate,
                limit_state,
            });
        }

        self.prev_app_bytes = new_prev;

        apps.sort_by(|a, b| {
            (b.rx_bytes_per_sec + b.tx_bytes_per_sec)
                .partial_cmp(&(a.rx_bytes_per_sec + a.tx_bytes_per_sec))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| (b.rx_bytes_total + b.tx_bytes_total).cmp(&(a.rx_bytes_total + a.tx_bytes_total)))
                .then_with(|| b.connection_count.cmp(&a.connection_count))
        });

        connections.sort_by(|a, b| {
            state_rank(&a.state)
                .cmp(&state_rank(&b.state))
                .then_with(|| (b.rx_bytes + b.tx_bytes).cmp(&(a.rx_bytes + a.tx_bytes)))
        });

        NetSnapshot { apps, connections }
    }
}

fn state_rank(state: &str) -> u8 {
    match state {
        "ESTABLISHED" => 0,
        "SYN_SENT" | "SYN_RECV" => 1,
        "CLOSE_WAIT" | "FIN_WAIT1" | "FIN_WAIT2" => 2,
        "LISTEN" => 3,
        _ => 4,
    }
}

struct SsTcpStats {
    by_endpoint: HashMap<(String, String), (u64, u64)>,
    by_pid: HashMap<(u32, String), (u64, u64, usize)>,
}

fn read_ss_tcp_stats() -> SsTcpStats {
    let mut by_endpoint = HashMap::new();
    let mut by_pid: HashMap<(u32, String), (u64, u64, usize)> = HashMap::new();

    let Ok(output) = Command::new("ss").args(["-tinp", "-H"]).output() else {
        return SsTcpStats { by_endpoint, by_pid };
    };
    if !output.status.success() {
        return SsTcpStats { by_endpoint, by_pid };
    }
    let text = String::from_utf8_lossy(&output.stdout);

    let mut current_local = String::new();
    let mut current_remote = String::new();
    let mut current_pid: Option<(u32, String)> = None;

    for line in text.lines() {
        if !line.starts_with(' ') && !line.starts_with('\t') {
            let mut cols = line.split_whitespace();
            if let (Some(l), Some(r)) = (cols.nth(3), cols.next()) {
                current_local = normalize_ss_addr(l);
                current_remote = normalize_ss_addr(r);
                current_pid = extract_ss_pid(line);
            } else {
                current_local.clear();
                current_remote.clear();
                current_pid = None;
            }
        } else if !current_local.is_empty() {
            let rx = extract_ss_metric(line, "bytes_received:");
            let tx = extract_ss_metric(line, "bytes_sent:");
            if rx > 0 || tx > 0 {
                by_endpoint.insert((current_local.clone(), current_remote.clone()), (rx, tx));
            }
            if let Some((pid, ref name)) = current_pid {
                let entry = by_pid.entry((pid, name.clone())).or_insert((0, 0, 0));
                entry.0 = entry.0.saturating_add(rx);
                entry.1 = entry.1.saturating_add(tx);
                entry.2 += 1;
            }
        }
    }

    SsTcpStats { by_endpoint, by_pid }
}

fn normalize_ss_addr(addr: &str) -> String {
    addr.trim_start_matches('[').replace("]:", ":")
}

fn extract_ss_pid(line: &str) -> Option<(u32, String)> {
    let users_idx = line.find("users:((")?;
    let rest = &line[users_idx + 8..];
    let name_start = rest.find('"')? + 1;
    let name_end = rest[name_start..].find('"')? + name_start;
    let name = rest[name_start..name_end].to_string();
    let pid_idx = rest.find("pid=")? + 4;
    let pid_str: String = rest[pid_idx..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let pid = pid_str.parse::<u32>().ok()?;
    Some((pid, name))
}

fn extract_ss_metric(line: &str, key: &str) -> u64 {
    let Some(idx) = line.find(key) else {
        return 0;
    };
    let mut val = 0u64;
    for b in line[idx + key.len()..].bytes() {
        if b.is_ascii_digit() {
            val = val.saturating_mul(10).saturating_add((b - b'0') as u64);
        } else {
            break;
        }
    }
    val
}

fn map_socket_inodes_to_procs() -> HashMap<u64, (u32, String)> {
    let mut map = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return map;
    };

    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let proc_path = entry.path();
        let Ok(fds) = fs::read_dir(proc_path.join("fd")) else {
            continue;
        };
        let comm = fs::read_to_string(proc_path.join("comm"))
            .unwrap_or_else(|_| format!("pid:{}", pid))
            .trim()
            .to_string();

        for fd in fds.flatten() {
            if let Ok(target) = fs::read_link(fd.path()) {
                let s = target.to_string_lossy();
                if let Some(inner) = s.strip_prefix("socket:[").and_then(|v| v.strip_suffix(']')) {
                    if let Ok(inode) = inner.parse::<u64>() {
                        map.insert(inode, (pid, comm.clone()));
                    }
                }
            }
        }
    }
    map
}

fn parse_proc_net_file(
    path: &str,
    proto: &str,
    is_tcp: bool,
    is_v6: bool,
    inode_to_proc: &HashMap<u64, (u32, String)>,
    ss_stats: &SsTcpStats,
    out: &mut Vec<SocketConnection>,
) {
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };

    for line in content.lines().skip(1) {
        let mut cols = line.split_whitespace();
        let Some(local_hex) = cols.nth(1) else { continue };
        let Some(remote_hex) = cols.next() else { continue };
        let Some(state_hex) = cols.next() else { continue };
        let Some(inode_str) = cols.nth(5) else { continue };

        let local_addr = decode_hex_addr(local_hex, is_v6);
        let remote_addr = decode_hex_addr(remote_hex, is_v6);
        let state = decode_socket_state(state_hex, is_tcp);
        let inode = inode_str.parse::<u64>().unwrap_or(0);

        let (pid, process_name) = match inode_to_proc.get(&inode) {
            Some((p, n)) => (Some(*p), n.clone()),
            None => (None, "system / root".to_string()),
        };

        let (rx_bytes, tx_bytes) = ss_stats
            .by_endpoint
            .get(&(local_addr.clone(), remote_addr.clone()))
            .copied()
            .unwrap_or((0, 0));

        out.push(SocketConnection {
            pid,
            process_name,
            protocol: proto.to_string(),
            local_addr,
            remote_addr,
            state,
            rx_bytes,
            tx_bytes,
        });
    }
}

fn decode_hex_addr(hex: &str, is_v6: bool) -> String {
    let Some((ip_hex, port_hex)) = hex.split_once(':') else {
        return hex.to_string();
    };
    let port = u16::from_str_radix(port_hex, 16).unwrap_or(0);

    if !is_v6 {
        if let Ok(raw) = u32::from_str_radix(ip_hex, 16) {
            return format!("{}:{}", Ipv4Addr::from(u32::from_be(raw)), port);
        }
    } else if ip_hex.len() == 32 {
        let mut bytes = [0u8; 16];
        let mut ok = true;
        for chunk in 0..4 {
            if let Ok(word) = u32::from_str_radix(&ip_hex[chunk * 8..(chunk + 1) * 8], 16) {
                bytes[chunk * 4..(chunk + 1) * 4].copy_from_slice(&word.to_le_bytes());
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            let ip = Ipv6Addr::from(bytes);
            if let Some(v4) = ip.to_ipv4_mapped() {
                return format!("{}:{}", v4, port);
            }
            return format!("{}:{}", ip, port);
        }
    }
    hex.to_string()
}

fn decode_socket_state(hex: &str, is_tcp: bool) -> String {
    if !is_tcp {
        return match hex {
            "01" => "ESTABLISHED",
            "07" => "UNCONN",
            _ => "UDP",
        }
        .to_string();
    }
    match hex {
        "01" => "ESTABLISHED",
        "02" => "SYN_SENT",
        "03" => "SYN_RECV",
        "04" => "FIN_WAIT1",
        "05" => "FIN_WAIT2",
        "06" => "TIME_WAIT",
        "07" => "CLOSE",
        "08" => "CLOSE_WAIT",
        "09" => "LAST_ACK",
        "0A" => "LISTEN",
        "0B" => "CLOSING",
        _ => "UNKNOWN",
    }
    .to_string()
}

/// Apply per-application network blocking or bandwidth limiting via cgroup v2 + nftables (`pkexec`).
pub fn apply_network_policy(pid: u32, policy: &NetLimitState) -> Result<(), String> {
    let cg_name = format!("sysmgr_{}", pid);
    let rule_spec = match policy {
        NetLimitState::Unlimited => None,
        NetLimitState::Blocked => Some("drop".to_string()),
        NetLimitState::LimitedKbps(kbps) => {
            Some(format!("limit rate over {} kbytes/second drop", (*kbps).max(1)))
        }
    };

    let script = match rule_spec {
        None => format!(
            r#"
set -e
for chain in out in; do
  handles=$(nft -a list chain inet sysmgr_net $chain 2>/dev/null | grep "{cg_name}" | sed -n 's/.*# handle \([0-9]*\).*/\1/p')
  for h in $handles; do
    nft delete rule inet sysmgr_net $chain handle $h || true
  done
done
if [ -d "/sys/fs/cgroup/{cg_name}" ]; then
  if [ -f "/sys/fs/cgroup/{cg_name}/cgroup.procs" ]; then
    while read -r p; do
      echo "$p" > /sys/fs/cgroup/cgroup.procs 2>/dev/null || true
    done < "/sys/fs/cgroup/{cg_name}/cgroup.procs"
  fi
  rmdir "/sys/fs/cgroup/{cg_name}" 2>/dev/null || true
fi
"#
        ),
        Some(action) => format!(
            r#"
set -e
nft add table inet sysmgr_net 2>/dev/null || true
nft add chain inet sysmgr_net out '{{ type filter hook output priority 0; policy accept; }}' 2>/dev/null || true
nft add chain inet sysmgr_net in '{{ type filter hook input priority 0; policy accept; }}' 2>/dev/null || true
for chain in out in; do
  handles=$(nft -a list chain inet sysmgr_net $chain 2>/dev/null | grep "{cg_name}" | sed -n 's/.*# handle \([0-9]*\).*/\1/p')
  for h in $handles; do
    nft delete rule inet sysmgr_net $chain handle $h || true
  done
done
mkdir -p "/sys/fs/cgroup/{cg_name}"
echo "{pid}" > "/sys/fs/cgroup/{cg_name}/cgroup.procs"
nft add rule inet sysmgr_net out socket cgroupv2 level 1 "{cg_name}" {action}
nft add rule inet sysmgr_net in socket cgroupv2 level 1 "{cg_name}" {action}
"#
        ),
    };

    let output = Command::new("pkexec")
        .args(["sh", "-c", &script])
        .output()
        .map_err(|e| format!("pkexec error: {}", e))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err("Authorization cancelled or failed".to_string())
        } else {
            Err(stderr)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_hex_ipv4() {
        assert_eq!(decode_hex_addr("0100007F:1F90", false), "127.0.0.1:8080");
        assert_eq!(decode_hex_addr("00000000:0050", false), "0.0.0.0:80");
    }

    #[test]
    fn test_decode_socket_state() {
        assert_eq!(decode_socket_state("01", true), "ESTABLISHED");
        assert_eq!(decode_socket_state("0A", true), "LISTEN");
        assert_eq!(decode_socket_state("07", false), "UNCONN");
    }

    #[test]
    fn test_net_monitor_sample() {
        let mut nm = NetMonitor::new();
        let snap = nm.sample();
        assert!(snap.connections.len() >= snap.apps.len() || snap.connections.is_empty());
    }
}
