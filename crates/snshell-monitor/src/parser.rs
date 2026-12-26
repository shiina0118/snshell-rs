use std::time::Instant;

use crate::metrics::{
    CpuMetrics, DiskMount, MemoryMetrics, NetInterfaceTraffic, ServerSnapshot,
};

/// Agentless single-roundtrip POSIX shell command executed over a dedicated SSH `exec` channel.
pub const REMOTE_PROBE_SCRIPT: &str = r#"
echo "===SNSHELL:HOST===" && uname -sr 2>/dev/null
echo "===SNSHELL:LOADAVG===" && cat /proc/loadavg 2>/dev/null
echo "===SNSHELL:STAT===" && head -n 1 /proc/stat 2>/dev/null
echo "===SNSHELL:MEMINFO===" && cat /proc/meminfo 2>/dev/null
echo "===SNSHELL:NETDEV===" && cat /proc/net/dev 2>/dev/null
echo "===SNSHELL:DF===" && df -Pk 2>/dev/null
"#;

/// Raw jiffies counter parsed from the aggregate `cpu` line of `/proc/stat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuRawSample {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuRawSample {
    pub fn parse_proc_stat(raw: &str) -> Option<Self> {
        let cpu_line = raw.lines().find(|line| line.starts_with("cpu "))?;
        let mut nums = cpu_line
            .split_whitespace()
            .skip(1)
            .filter_map(|part| part.parse::<u64>().ok());

        Some(Self {
            user: nums.next()?,
            nice: nums.next()?,
            system: nums.next()?,
            idle: nums.next()?,
            iowait: nums.next().unwrap_or(0),
            irq: nums.next().unwrap_or(0),
            softirq: nums.next().unwrap_or(0),
            steal: nums.next().unwrap_or(0),
        })
    }

    pub fn total(&self) -> u64 {
        self.user
            + self.nice
            + self.system
            + self.idle
            + self.iowait
            + self.irq
            + self.softirq
            + self.steal
    }

    pub fn delta_usage(&self, previous: &Self) -> (f32, f32, f32, f32) {
        let total_delta = self.total().saturating_sub(previous.total());
        if total_delta == 0 {
            return (0.0, 0.0, 0.0, 0.0);
        }

        let user_d = (self.user + self.nice).saturating_sub(previous.user + previous.nice);
        let sys_d = (self.system + self.irq + self.softirq)
            .saturating_sub(previous.system + previous.irq + previous.softirq);
        let iowait_d = self.iowait.saturating_sub(previous.iowait);
        let idle_d = self.idle.saturating_sub(previous.idle);
        let busy_d = total_delta.saturating_sub(idle_d);

        let scale = 100.0 / (total_delta as f32);
        (
            (busy_d as f32 * scale).clamp(0.0, 100.0),
            (user_d as f32 * scale).clamp(0.0, 100.0),
            (sys_d as f32 * scale).clamp(0.0, 100.0),
            (iowait_d as f32 * scale).clamp(0.0, 100.0),
        )
    }
}

/// Raw cumulative byte counter per network interface from `/proc/net/dev`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetRawSample {
    pub interface: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub fn parse_proc_net_dev(raw: &str) -> Vec<NetRawSample> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let Some((iface_raw, rest)) = line.split_once(':') else {
            continue;
        };
        let iface = iface_raw.trim();
        if iface.is_empty() || iface == "lo" {
            continue;
        }
        let cols: Vec<&str> = rest.split_whitespace().collect();
        if cols.len() < 9 {
            continue;
        }
        let Ok(rx_bytes) = cols[0].parse::<u64>() else {
            continue;
        };
        let Ok(tx_bytes) = cols[8].parse::<u64>() else {
            continue;
        };
        out.push(NetRawSample {
            interface: iface.to_string(),
            rx_bytes,
            tx_bytes,
        });
    }
    out
}

/// Parses Linux `/proc/loadavg` (`0.42 0.38 0.31 2/418 9912`).
pub fn parse_proc_loadavg(raw: &str) -> Option<[f32; 3]> {
    let mut parts = raw.split_whitespace();
    Some([
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ])
}

/// Parses Linux `/proc/meminfo` (kB values) into `MemoryMetrics` (MB values).
pub fn parse_proc_meminfo(raw: &str) -> Option<MemoryMetrics> {
    let mut mem_total_kb = None;
    let mut mem_available_kb = None;
    let mut mem_free_kb = 0u64;
    let mut buffers_kb = 0u64;
    let mut cached_kb = 0u64;
    let mut swap_total_kb = 0u64;
    let mut swap_free_kb = 0u64;

    for line in raw.lines() {
        let mut tokens = line.split_whitespace();
        let Some(key) = tokens.next() else {
            continue;
        };
        let Some(val) = tokens.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        match key {
            "MemTotal:" => mem_total_kb = Some(val),
            "MemAvailable:" => mem_available_kb = Some(val),
            "MemFree:" => mem_free_kb = val,
            "Buffers:" => buffers_kb = val,
            "Cached:" => cached_kb = val,
            "SwapTotal:" => swap_total_kb = val,
            "SwapFree:" => swap_free_kb = val,
            _ => {}
        }
    }

    let total_kb = mem_total_kb?;
    let avail_kb = mem_available_kb.unwrap_or(mem_free_kb + buffers_kb + cached_kb);
    let used_kb = total_kb.saturating_sub(avail_kb);
    let swap_used_kb = swap_total_kb.saturating_sub(swap_free_kb);

    Some(MemoryMetrics {
        total_mb: total_kb / 1024,
        used_mb: used_kb / 1024,
        cached_mb: (cached_kb + buffers_kb) / 1024,
        swap_total_mb: swap_total_kb / 1024,
        swap_used_mb: swap_used_kb / 1024,
    })
}

/// Parses POSIX `df -Pk` output (1K-blocks) into `DiskMount` records.
pub fn parse_df_posix(raw: &str) -> Vec<DiskMount> {
    let mut mounts = Vec::new();
    for line in raw.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        let fs = cols[0];
        if fs.starts_with("tmpfs") || fs.starts_with("devtmpfs") || fs.starts_with("overlay") {
            continue;
        }
        let Ok(total_kb) = cols[1].parse::<f64>() else {
            continue;
        };
        let Ok(used_kb) = cols[2].parse::<f64>() else {
            continue;
        };
        if total_kb <= 0.0 {
            continue;
        }
        mounts.push(DiskMount {
            filesystem: fs.to_string(),
            mount_point: cols[5].to_string(),
            total_gb: (total_kb / (1024.0 * 1024.0)) as f32,
            used_gb: (used_kb / (1024.0 * 1024.0)) as f32,
        });
    }
    mounts
}

/// Stateful delta tracker turning successive `REMOTE_PROBE_SCRIPT` outputs into live `ServerSnapshot`s.
#[derive(Default)]
pub struct LiveProbeTracker {
    prev_cpu: Option<CpuRawSample>,
    prev_net: Vec<NetRawSample>,
    prev_at: Option<Instant>,
    cpu_history: Vec<f32>,
}

impl LiveProbeTracker {
    pub fn ingest_bundle(
        &mut self,
        hostname: &str,
        ip_addr: &str,
        os_hint: &str,
        bundle: &str,
    ) -> Option<ServerSnapshot> {
        let extract = |marker: &str| -> &str {
            let Some(start) = bundle.find(marker) else {
                return "";
            };
            let after = &bundle[start + marker.len()..];
            let end = after.find("===SNSHELL:").unwrap_or(after.len());
            after[..end].trim()
        };

        let kernel = {
            let k = extract("===SNSHELL:HOST===");
            if k.is_empty() {
                "Linux".to_string()
            } else {
                k.lines().next().unwrap_or("Linux").to_string()
            }
        };
        let load_avg = parse_proc_loadavg(extract("===SNSHELL:LOADAVG===")).unwrap_or([0.0; 3]);
        let memory = parse_proc_meminfo(extract("===SNSHELL:MEMINFO==="))?;
        let cpu_raw = CpuRawSample::parse_proc_stat(extract("===SNSHELL:STAT==="))?;
        let net_raw = parse_proc_net_dev(extract("===SNSHELL:NETDEV==="));
        let disks = parse_df_posix(extract("===SNSHELL:DF==="));

        let now = Instant::now();
        let elapsed_secs = self
            .prev_at
            .map(|t| now.duration_since(t).as_secs_f32().max(0.2))
            .unwrap_or(1.0);

        let (usage_percent, user_percent, system_percent, iowait_percent) =
            if let Some(prev) = &self.prev_cpu {
                cpu_raw.delta_usage(prev)
            } else {
                ((load_avg[0] * 12.0).clamp(0.5, 99.0), 0.0, 0.0, 0.0)
            };

        self.cpu_history.push(usage_percent);
        if self.cpu_history.len() > 16 {
            self.cpu_history.remove(0);
        }

        let mut network = Vec::new();
        for cur in &net_raw {
            let (rx_kbps, tx_kbps) = if let Some(prev) =
                self.prev_net.iter().find(|p| p.interface == cur.interface)
            {
                let rx_d = cur.rx_bytes.saturating_sub(prev.rx_bytes) as f32;
                let tx_d = cur.tx_bytes.saturating_sub(prev.tx_bytes) as f32;
                ((rx_d / 1024.0) / elapsed_secs, (tx_d / 1024.0) / elapsed_secs)
            } else {
                (0.0, 0.0)
            };
            network.push(NetInterfaceTraffic {
                interface: cur.interface.clone(),
                rx_kbps,
                tx_kbps,
                total_rx_gb: cur.rx_bytes as f32 / (1024.0 * 1024.0 * 1024.0),
                total_tx_gb: cur.tx_bytes as f32 / (1024.0 * 1024.0 * 1024.0),
            });
        }

        self.prev_cpu = Some(cpu_raw);
        self.prev_net = net_raw;
        self.prev_at = Some(now);

        Some(ServerSnapshot {
            hostname: hostname.to_string(),
            ip_addr: ip_addr.to_string(),
            kernel,
            os_name: os_hint.to_string(),
            uptime_human: "在线".into(),
            cpu: CpuMetrics {
                usage_percent,
                user_percent,
                system_percent,
                iowait_percent,
                cores: 0,
                load_avg,
                history: self.cpu_history.clone(),
            },
            memory,
            network,
            disks,
            top_processes: Vec::new(),
        })
    }
}
