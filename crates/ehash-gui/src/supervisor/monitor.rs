use std::fs;

/// Resource statistics for a running process.
#[derive(Debug, Clone, Default)]
pub struct ProcessStats {
    pub cpu_percent: f32,
    pub rss_mb: f32,
}

/// Read process stats from /proc/{pid}/stat.
///
/// Returns CPU time (in clock ticks, to be interpreted externally) and RSS in pages.
/// For simplicity, we compute RSS in MB directly and leave cpu_percent as a
/// snapshot-based approximation (total CPU ticks / uptime).
pub fn read_process_stats(pid: u32) -> Option<ProcessStats> {
    // Read /proc/{pid}/stat
    let stat_path = format!("/proc/{}/stat", pid);
    let stat_content = fs::read_to_string(&stat_path).ok()?;

    // Fields in /proc/pid/stat are space-separated. The comm field (index 1) can contain
    // spaces and is enclosed in parentheses. We find the closing ')' to parse correctly.
    let close_paren = stat_content.rfind(')')?;
    let after_comm = &stat_content[close_paren + 2..]; // skip ") "
    let fields: Vec<&str> = after_comm.split_whitespace().collect();

    // After comm, field indices (0-based from after_comm):
    // 0: state, 1: ppid, 2: pgrp, 3: session, 4: tty_nr, 5: tpgid,
    // 6: flags, 7: minflt, 8: cminflt, 9: majflt, 10: cmajflt,
    // 11: utime, 12: stime, ... 21: rss (field index 23 in full stat, 21 after comm)
    if fields.len() < 22 {
        return None;
    }

    let utime: u64 = fields[11].parse().ok()?;
    let stime: u64 = fields[12].parse().ok()?;
    let rss_pages: u64 = fields[21].parse().ok()?;

    // Get system page size and clock ticks per second
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    let clock_ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as f32;

    let rss_mb = (rss_pages * page_size) as f32 / (1024.0 * 1024.0);

    // Read process uptime from /proc/{pid}/stat field starttime vs system uptime
    // For simplicity, compute CPU percent as total_ticks / (uptime * clock_ticks_per_sec)
    let uptime_content = fs::read_to_string("/proc/uptime").ok()?;
    let system_uptime: f32 = uptime_content
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;

    // starttime is field 19 after comm (0-based)
    let starttime: u64 = fields[19].parse().ok()?;
    let process_uptime = system_uptime - (starttime as f32 / clock_ticks);

    let cpu_percent = if process_uptime > 0.0 {
        let total_time = (utime + stime) as f32 / clock_ticks;
        (total_time / process_uptime) * 100.0
    } else {
        0.0
    };

    Some(ProcessStats { cpu_percent, rss_mb })
}
