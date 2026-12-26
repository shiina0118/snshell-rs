pub mod metrics;
pub mod parser;

pub use metrics::{
    CpuMetrics, DiskMount, MemoryMetrics, NetInterfaceTraffic, ProcessStat, ServerSnapshot,
};
pub use parser::{
    CpuRawSample, LiveProbeTracker, NetRawSample, REMOTE_PROBE_SCRIPT, parse_df_posix,
    parse_proc_loadavg, parse_proc_meminfo, parse_proc_net_dev,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_linux_proc_meminfo_and_loadavg() {
        let raw_mem = "\
MemTotal:       16384000 kB
MemFree:         2048000 kB
MemAvailable:    8192000 kB
Buffers:          512000 kB
Cached:          4096000 kB
SwapTotal:       4194304 kB
SwapFree:        3670016 kB
";
        let mem = parse_proc_meminfo(raw_mem).expect("valid meminfo");
        assert_eq!(mem.total_mb, 16000);
        assert_eq!(mem.used_mb, 8000);
        assert!((mem.usage_percent() - 50.0).abs() < 0.1);
        assert_eq!(mem.swap_total_mb, 4096);
        assert_eq!(mem.swap_used_mb, 512);

        let load = parse_proc_loadavg("0.64 0.52 0.41 2/510 12041").expect("valid loadavg");
        assert!((load[0] - 0.64).abs() < 0.001);
    }

    #[test]
    fn computes_cpu_delta_from_proc_stat() {
        let s1 = CpuRawSample::parse_proc_stat("cpu  1000 0 500 8500 0 0 0 0").unwrap();
        let s2 = CpuRawSample::parse_proc_stat("cpu  1300 0 600 9100 100 0 0 0").unwrap();
        let (busy, user, sys, iowait) = s2.delta_usage(&s1);
        // Delta total = 1100; user=300, sys=100, idle=600, iowait=100 => busy=500/1100 (~45.45%)
        assert!((busy - 45.45).abs() < 0.2);
        assert!(user > sys);
        assert!(iowait > 8.0);
    }

    #[test]
    fn parses_posix_df_mounts() {
        let raw_df = "\
Filesystem     1024-blocks      Used Available Capacity Mounted on
/dev/nvme0n1p1   125829120  52428800  73400320      42% /
tmpfs              8192000      1024   8190976       1% /run
/dev/nvme1n1     524288000 209715200 314572800      40% /data
";
        let mounts = parse_df_posix(raw_df);
        assert_eq!(mounts.len(), 2);
        assert_eq!(mounts[0].mount_point, "/");
        assert_eq!(mounts[1].mount_point, "/data");
    }
}
