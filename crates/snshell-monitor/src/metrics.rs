use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CpuMetrics {
    pub usage_percent: f32,
    pub user_percent: f32,
    pub system_percent: f32,
    pub iowait_percent: f32,
    pub cores: u16,
    pub load_avg: [f32; 3],
    pub history: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryMetrics {
    pub total_mb: u64,
    pub used_mb: u64,
    pub cached_mb: u64,
    pub swap_total_mb: u64,
    pub swap_used_mb: u64,
}

impl MemoryMetrics {
    pub fn usage_percent(&self) -> f32 {
        if self.total_mb == 0 {
            return 0.0;
        }
        ((self.used_mb as f32 / self.total_mb as f32) * 100.0).clamp(0.0, 100.0)
    }

    pub fn swap_percent(&self) -> f32 {
        if self.swap_total_mb == 0 {
            return 0.0;
        }
        ((self.swap_used_mb as f32 / self.swap_total_mb as f32) * 100.0).clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetInterfaceTraffic {
    pub interface: String,
    pub rx_kbps: f32,
    pub tx_kbps: f32,
    pub total_rx_gb: f32,
    pub total_tx_gb: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskMount {
    pub mount_point: String,
    pub filesystem: String,
    pub used_gb: f32,
    pub total_gb: f32,
}

impl DiskMount {
    pub fn usage_percent(&self) -> f32 {
        if self.total_gb <= 0.0 {
            return 0.0;
        }
        ((self.used_gb / self.total_gb) * 100.0).clamp(0.0, 100.0)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessStat {
    pub pid: u32,
    pub name: String,
    pub user: String,
    pub cpu_percent: f32,
    pub mem_mb: u64,
}

/// Complete telemetry snapshot rendered in the FinalShell-style left monitor panel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSnapshot {
    pub hostname: String,
    pub ip_addr: String,
    pub kernel: String,
    pub os_name: String,
    pub uptime_human: String,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub network: Vec<NetInterfaceTraffic>,
    pub disks: Vec<DiskMount>,
    pub top_processes: Vec<ProcessStat>,
}

impl ServerSnapshot {
    /// Generates a deterministic, smoothly varying snapshot per server & sample tick
    /// for offline workbench preview before live SSH credentials are supplied.
    pub fn demo_for_host(hostname: &str, ip_addr: &str, os_name: &str, tick: u64) -> Self {
        let seed: u64 = hostname
            .bytes()
            .fold(17u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
        let phase = ((tick.wrapping_add(seed % 19)) % 12) as f32;
        let wave = (phase * 0.55).sin();
        let wave_cos = (phase * 0.42).cos();

        let base_cpu = 18.0 + (seed % 42) as f32;
        let cpu_usage = (base_cpu + wave * 9.5).clamp(4.0, 96.0);
        let user_pct = (cpu_usage * 0.68).clamp(1.0, 90.0);
        let sys_pct = (cpu_usage * 0.24).clamp(0.5, 40.0);
        let iowait_pct = (cpu_usage - user_pct - sys_pct).max(0.2);

        let history: Vec<f32> = (0..14)
            .map(|idx| {
                let p = ((tick + idx + (seed % 11)) % 12) as f32;
                (base_cpu + (p * 0.55).sin() * 11.0).clamp(5.0, 95.0)
            })
            .collect();

        let total_mb = if hostname.contains("pg") || hostname.contains("db") {
            32_768
        } else if hostname.contains("edge") || hostname.contains("hk") {
            8_192
        } else {
            16_384
        };
        let used_ratio = 0.42 + ((seed % 30) as f32 / 100.0) + wave_cos * 0.03;
        let used_mb = ((total_mb as f32) * used_ratio.clamp(0.2, 0.91)) as u64;
        let cached_mb = total_mb / 6;

        let rx_kbps = (420.0 + (seed % 1800) as f32 + wave.abs() * 680.0).max(24.0);
        let tx_kbps = (310.0 + (seed % 1450) as f32 + wave_cos.abs() * 540.0).max(18.0);

        let primary_proc = if hostname.contains("pg") {
            ("postgres: writer", "postgres", 980)
        } else if hostname.contains("valkey") || hostname.contains("redis") {
            ("valkey-server", "ops", 1420)
        } else if hostname.contains("k8s") {
            ("kubelet", "root", 640)
        } else {
            ("nginx: worker", "www-data", 412)
        };

        Self {
            hostname: hostname.to_string(),
            ip_addr: ip_addr.to_string(),
            kernel: "Linux 6.11.8-x86_64".into(),
            os_name: os_name.to_string(),
            uptime_human: format!("{} 天 {} 小时", 14 + (seed % 65), 3 + (tick / 6) % 21),
            cpu: CpuMetrics {
                usage_percent: cpu_usage,
                user_percent: user_pct,
                system_percent: sys_pct,
                iowait_percent: iowait_pct,
                cores: if total_mb >= 32_768 { 16 } else { 8 },
                load_avg: [
                    (cpu_usage / 25.0).max(0.12),
                    (base_cpu / 26.5).max(0.15),
                    (base_cpu / 29.0).max(0.10),
                ],
                history,
            },
            memory: MemoryMetrics {
                total_mb,
                used_mb,
                cached_mb,
                swap_total_mb: 4_096,
                swap_used_mb: 256 + ((seed % 5) * 96),
            },
            network: vec![
                NetInterfaceTraffic {
                    interface: "eth0".into(),
                    rx_kbps,
                    tx_kbps,
                    total_rx_gb: 128.4 + (seed % 90) as f32 + (tick as f32 * 0.02),
                    total_tx_gb: 94.7 + (seed % 70) as f32 + (tick as f32 * 0.015),
                },
                NetInterfaceTraffic {
                    interface: "docker0".into(),
                    rx_kbps: rx_kbps * 0.18,
                    tx_kbps: tx_kbps * 0.16,
                    total_rx_gb: 19.2,
                    total_tx_gb: 18.9,
                },
            ],
            disks: vec![
                DiskMount {
                    mount_point: "/".into(),
                    filesystem: "/dev/nvme0n1p1".into(),
                    used_gb: 46.8 + (seed % 28) as f32,
                    total_gb: 120.0,
                },
                DiskMount {
                    mount_point: "/data".into(),
                    filesystem: "/dev/nvme1n1".into(),
                    used_gb: 218.5 + (seed % 140) as f32,
                    total_gb: 500.0,
                },
            ],
            top_processes: vec![
                ProcessStat {
                    pid: 1842,
                    name: primary_proc.0.into(),
                    user: primary_proc.1.into(),
                    cpu_percent: (cpu_usage * 0.44).clamp(1.2, 65.0),
                    mem_mb: primary_proc.2,
                },
                ProcessStat {
                    pid: 2419,
                    name: "snshell-probe".into(),
                    user: "root".into(),
                    cpu_percent: 0.4,
                    mem_mb: 14,
                },
                ProcessStat {
                    pid: 934,
                    name: "containerd".into(),
                    user: "root".into(),
                    cpu_percent: (cpu_usage * 0.19).clamp(0.8, 22.0),
                    mem_mb: 318,
                },
                ProcessStat {
                    pid: 612,
                    name: "node_exporter".into(),
                    user: "prometheus".into(),
                    cpu_percent: 1.1,
                    mem_mb: 48,
                },
            ],
        }
    }
}
