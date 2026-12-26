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

/// Complete telemetry snapshot collected from live remote `/proc` probes.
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
