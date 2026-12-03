//! Parses one frame of the Linux script.

use std::collections::HashSet;

use crate::{CpuTimes, DiskCounters, Filesystem, HostInfo, NetworkCounters, Reading, Temperature};

/// Interfaces that carry no traffic of their own: loopback, bridges and
/// container plumbing, which would count the same bytes twice.
const VIRTUAL_INTERFACES: &[&str] = &[
    "lo", "veth", "docker", "br-", "virbr", "vnet", "cni", "flannel", "cali", "kube", "tap",
];
/// Block devices that are not physical disks, or that stack on other disks.
const VIRTUAL_DISKS: &[&str] = &["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"];
/// File systems with nothing on a disk.
const VIRTUAL_FILESYSTEMS: &[&str] = &[
    "tmpfs", "devtmpfs", "overlay", "squashfs", "udev", "none", "shm", "efivarfs", "proc", "sysfs",
];
const VIRTUAL_MOUNTS: &[&str] = &["/proc", "/sys", "/dev", "/run", "/snap", "/var/lib/docker"];

/// Turns a frame's lines into a reading.
#[expect(clippy::too_many_lines, reason = "predates the limit")]
pub(crate) fn parse(frame: &str) -> Reading {
    let mut reading = Reading::default();
    let mut section = "";
    let mut host = HostInfo::default();
    let mut cores = Vec::new();
    let mut memory = Memory::default();
    let mut network: Option<NetworkCounters> = None;
    let mut blocks = HashSet::new();
    let mut disks = Vec::new();
    let mut filesystem_sources = HashSet::new();
    let mut temperatures = Vec::new();

    let mut has_diskstats = false;
    for line in frame.split_terminator('\n') {
        if let Some(name) = line.strip_prefix("@@") {
            section = name;
            match section {
                "netdev" => network = Some(NetworkCounters::default()),
                "temp" => reading.temperatures = Some(Vec::new()),
                "df" => {
                    reading.filesystems.get_or_insert_with(Vec::new);
                }
                "diskstats" => has_diskstats = true,
                _ => {}
            }
            continue;
        }
        match section {
            "uptime" => {
                if let Some(up) = number::<f64>(line) {
                    reading.uptime = Some(up);
                    reading.clock = Some(up);
                }
            }
            "host" => host_line(&mut host, line),
            "stat" => {
                if let Some((name, times)) = cpu_line(line) {
                    if name == "cpu" {
                        reading.cpu = Some(times);
                    } else {
                        cores.push(times);
                    }
                }
            }
            "meminfo" => memory.line(line),
            "loadavg" => {
                let mut values = line
                    .split_whitespace()
                    .filter_map(|v| v.parse::<f64>().ok());
                if let (Some(one), Some(five), Some(fifteen), None) =
                    (values.next(), values.next(), values.next(), values.next())
                {
                    reading.load = Some([one, five, fifteen]);
                }
            }
            "netdev" => {
                if let (Some(total), Some(counters)) = (network.as_mut(), interface_line(line)) {
                    total.received = total.received.saturating_add(counters.received);
                    total.sent = total.sent.saturating_add(counters.sent);
                }
            }
            "blocks" => {
                blocks.insert(line.trim());
            }
            "diskstats" => {
                if let Some(disk) = disk_line(line) {
                    disks.push(disk);
                }
            }
            "df" => {
                if let Some(filesystem) = df_line(line, &mut filesystem_sources) {
                    reading
                        .filesystems
                        .get_or_insert_with(Vec::new)
                        .push(filesystem);
                }
            }
            "temp" => {
                if let Some(temperature) = temperature_line(line) {
                    temperatures.push(temperature);
                }
            }
            _ => {}
        }
    }

    if !host.is_empty() {
        reading.host = Some(host);
    }
    if !cores.is_empty() {
        reading.cores = Some(cores);
    }
    reading.memory = memory.memory();
    reading.swap = memory.swap();
    reading.network = network;
    if has_diskstats {
        let mut total = DiskCounters::default();
        for (name, counters) in disks {
            if physical_disk(name, &blocks) {
                total.read = total.read.saturating_add(counters.read);
                total.written = total.written.saturating_add(counters.written);
            }
        }
        reading.disk_io = Some(total);
    }
    if let Some(list) = reading.temperatures.as_mut() {
        *list = temperatures;
    }
    reading
}

fn number<T: std::str::FromStr>(text: &str) -> Option<T> {
    text.split_whitespace().next()?.parse().ok()
}

fn host_line(host: &mut HostInfo, line: &str) {
    let Some((key, value)) = line.split_once(' ') else {
        return;
    };
    let value = value.trim().trim_matches(['"', '\'']).to_owned();
    match key {
        "hostname" => host.hostname = value,
        "kernel" => host.kernel = value,
        "os" => host.os = value,
        "cpu" if host.cpu_model.is_empty() => host.cpu_model = value,
        _ => {}
    }
}

/// `cpu  user nice system idle iowait irq softirq steal …`
fn cpu_line(line: &str) -> Option<(&str, CpuTimes)> {
    let mut fields = line.split_whitespace();
    let name = fields.next()?;
    let mut values = fields.take(8).filter_map(|v| v.parse::<u64>().ok());
    let active = values.next()? + values.next()? + values.next()?;
    let idle = values.next()? + values.next().unwrap_or_default();
    let total = active + idle + values.sum::<u64>();
    Some((
        name,
        CpuTimes {
            busy: total.saturating_sub(idle),
            total,
        },
    ))
}

#[derive(Default)]
struct Memory {
    total: Option<u64>,
    free: Option<u64>,
    available: Option<u64>,
    buffers: u64,
    cached: u64,
    swap_total: Option<u64>,
    swap_free: Option<u64>,
}

impl Memory {
    fn line(&mut self, line: &str) {
        let Some((key, value)) = line.split_once(' ') else {
            return;
        };
        let Some(kib) = number::<u64>(value) else {
            return;
        };
        let bytes = kib.saturating_mul(1024);
        match key {
            "MemTotal:" => self.total = Some(bytes),
            "MemFree:" => self.free = Some(bytes),
            "MemAvailable:" => self.available = Some(bytes),
            "Buffers:" => self.buffers = bytes,
            "Cached:" => self.cached = bytes,
            "SwapTotal:" => self.swap_total = Some(bytes),
            "SwapFree:" => self.swap_free = Some(bytes),
            _ => {}
        }
    }

    fn memory(&self) -> Option<(u64, u64)> {
        let total = self.total?;
        // Kernels before 3.14 have no MemAvailable: estimate it.
        let available = self
            .available
            .or_else(|| Some(self.free? + self.buffers + self.cached))?;
        Some((total, available.min(total)))
    }

    fn swap(&self) -> Option<(u64, u64)> {
        let total = self.swap_total?;
        Some((total, self.swap_free.unwrap_or(total).min(total)))
    }
}

/// `eth0: rx_bytes packets … tx_bytes …`; the colon may touch the number.
fn interface_line(line: &str) -> Option<NetworkCounters> {
    let (name, counters) = line.split_once(':')?;
    let name = name.trim();
    if VIRTUAL_INTERFACES
        .iter()
        .any(|prefix| name.starts_with(prefix))
    {
        return None;
    }
    let mut values = counters
        .split_whitespace()
        .filter_map(|v| v.parse::<u64>().ok());
    Some(NetworkCounters {
        received: values.next()?,
        sent: values.nth(7)?,
    })
}

/// `major minor name reads merged sectors_read ms writes merged sectors_written …`
fn disk_line(line: &str) -> Option<(&str, DiskCounters)> {
    let mut fields = line.split_whitespace();
    let name = fields.nth(2)?;
    let read = fields.nth(2)?.parse::<u64>().ok()?;
    let written = fields.nth(3)?.parse::<u64>().ok()?;
    // Sectors in diskstats are always 512 bytes, whatever the device's own size.
    Some((
        name,
        DiskCounters {
            read: read.saturating_mul(512),
            written: written.saturating_mul(512),
        },
    ))
}

/// Whole physical disks only: partitions would count their disk twice.
fn physical_disk(name: &str, blocks: &HashSet<&str>) -> bool {
    if VIRTUAL_DISKS.iter().any(|prefix| name.starts_with(prefix)) {
        return false;
    }
    if !blocks.is_empty() {
        return blocks.contains(name);
    }
    // Without /sys: whole disks by their usual names.
    let letters = |prefix: &str| {
        name.strip_prefix(prefix)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase()))
    };
    let numbered = |prefix: &str, infix: Option<char>| {
        name.strip_prefix(prefix).is_some_and(|rest| match infix {
            Some(infix) => rest
                .split_once(infix)
                .is_some_and(|(a, b)| digits(a) && digits(b)),
            None => digits(rest),
        })
    };
    letters("sd")
        || letters("vd")
        || letters("xvd")
        || letters("hd")
        || numbered("nvme", Some('n'))
        || numbered("mmcblk", None)
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// `source 1024-blocks used available capacity mount…`
fn df_line<'a>(line: &'a str, sources: &mut HashSet<&'a str>) -> Option<Filesystem> {
    let mut fields = line.split_whitespace();
    let source = fields.next()?;
    let size: u64 = fields.next()?.parse().ok()?;
    let _used: u64 = fields.next()?.parse().ok()?;
    let available: u64 = fields.next()?.parse().ok()?;
    let _capacity = fields.next()?;
    let first = fields.next()?;
    let virtual_source = VIRTUAL_FILESYSTEMS.contains(&source) || source.starts_with("/dev/loop");
    let virtual_mount = VIRTUAL_MOUNTS.iter().any(|prefix| {
        first.strip_prefix(prefix).is_some_and(|suffix| {
            suffix.starts_with('/') || (suffix.is_empty() && fields.clone().next().is_none())
        })
    });
    if size == 0 || virtual_source || virtual_mount || !sources.insert(source) {
        return None;
    }
    let mount = join_words(first, fields);
    let total = size.saturating_mul(1024);
    // Space reserved for root counts as used, as df's own percentage does.
    let used = total.saturating_sub(available.saturating_mul(1024));
    Some(Filesystem { mount, total, used })
}

/// `millidegrees name [label…]`
fn temperature_line(line: &str) -> Option<Temperature> {
    let (value, label) = line.split_once(' ')?;
    let celsius = value.parse::<f32>().ok()? / 1000.0;
    if !(-40.0..=150.0).contains(&celsius) || celsius == 0.0 {
        return None;
    }
    let mut words = label.split_whitespace();
    let label = words
        .next()
        .map_or_else(String::new, |first| join_words(first, words));
    Some(Temperature { label, celsius })
}

fn join_words(first: &str, remaining: std::str::SplitWhitespace<'_>) -> String {
    let length = first.len() + remaining.clone().map(|word| 1 + word.len()).sum::<usize>();
    let mut value = String::with_capacity(length);
    value.push_str(first);
    for word in remaining {
        value.push(' ');
        value.push_str(word);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = "@@uptime
3600.50
@@host
hostname box
kernel 6.8.0
os \"Ubuntu 24.04 LTS\"
cpu  AMD Ryzen 7 5800X
@@stat
cpu  100 0 100 700 100 0 0 0 0 0
cpu0 50 0 50 350 50 0 0 0 0 0
cpu1 50 0 50 350 50 0 0 0 0 0
@@meminfo
MemTotal: 16000
MemFree: 2000
MemAvailable: 8000
SwapTotal: 4000
SwapFree: 3000
@@loadavg
0.50 0.25 0.10
@@netdev
lo: 999 0 0 0 0 0 0 0 999 0 0 0 0 0 0 0
eth0:1000 5 0 0 0 0 0 0 2000 5 0 0 0 0 0 0
wlan0: 10 1 0 0 0 0 0 0 20 1 0 0 0 0 0 0
docker0: 77 1 0 0 0 0 0 0 77 1 0 0 0 0 0 0
@@blocks
sda
loop0
@@diskstats
   8       0 sda 10 0 100 0 20 0 200 0 0 0 0
   8       1 sda1 10 0 100 0 20 0 200 0 0 0 0
   7       0 loop0 1 0 50 0 0 0 0 0 0 0 0
@@df
Filesystem     1024-blocks      Used Available Capacity Mounted on
/dev/sda1         1000       600       300      67% /
/dev/sda1         1000       600       300      67% /home
tmpfs              100        10        90      10% /run
/dev/sdb1         2000       100      1900       5% /mnt/My Data
@@temp
45000 coretemp Package id 0
38500 nvme Composite
0 acpitz
";

    #[test]
    fn a_full_frame_is_read() {
        let reading = parse(FRAME);
        assert_eq!(reading.clock, Some(3600.5));
        let host = reading.host.unwrap();
        assert_eq!(host.os, "Ubuntu 24.04 LTS");
        assert_eq!(host.cpu_model, "AMD Ryzen 7 5800X");
        assert_eq!(
            reading.cpu,
            Some(CpuTimes {
                busy: 200,
                total: 1000
            })
        );
        assert_eq!(reading.cores.unwrap().len(), 2);
        assert_eq!(reading.memory, Some((16000 * 1024, 8000 * 1024)));
        assert_eq!(reading.swap, Some((4000 * 1024, 3000 * 1024)));
        assert_eq!(reading.load, Some([0.5, 0.25, 0.1]));
        assert_eq!(
            reading.network,
            Some(NetworkCounters {
                received: 1010,
                sent: 2020
            })
        );
        assert_eq!(
            reading.disk_io,
            Some(DiskCounters {
                read: 100 * 512,
                written: 200 * 512
            })
        );
        let filesystems = reading.filesystems.unwrap();
        assert_eq!(filesystems.len(), 2);
        assert_eq!(filesystems[0].mount, "/");
        assert_eq!(filesystems[0].used, 700 * 1024);
        assert_eq!(filesystems[1].mount, "/mnt/My Data");
        let temperatures = reading.temperatures.unwrap();
        assert_eq!(temperatures.len(), 2);
        assert_eq!(temperatures[0].label, "coretemp Package id 0");
        assert_eq!(temperatures[0].celsius, 45.0);
    }

    #[test]
    fn missing_sections_stay_unknown() {
        let reading = parse("@@uptime\n12.0\n@@meminfo\nMemTotal: 100\nMemFree: 10\nCached: 20\n");
        assert_eq!(reading.memory, Some((102_400, 30_720)));
        assert_eq!(reading.cpu, None);
        assert_eq!(reading.network, None);
        assert_eq!(reading.filesystems, None);
        assert_eq!(reading.host, None);
    }

    #[test]
    fn full_reports_keep_the_first_eligible_mount_and_numeric_field_rules() {
        let report = parse(
            "@@loadavg\n0.1 skipped 0.2 0.3\n10 20 30 40\n\
             @@netdev\neth0: 10 bad 1 2 3 4 5 6 7 20 99\n\
             @@diskstats\n8 0 sda 1 2 7 4 5 6 11\n8 1 sdb 1 2 invalid 4 5 6 99\n\
             @@blocks\nsda\nsdb\n\
             @@df\n/dev/sda1 1000 2 3 80% /proc/subdir\n\
             /dev/sda1 1000 2 3 80% /mnt/First  Mount\n\
             @@df\n/dev/sda1 999 2 3 80% /mnt/Secondary\n\
             /dev/sdb1 1000 2 3 80% /proc\n\
             /dev/sdb1 1000 2 3 80% /proc unrelated\n\
             /dev/sdc1 1000 2 3 80% /proc-sim\n\
             @@temp\n45000    coretemp\tPackage  0\n45001 \n",
        );
        assert_eq!(report.load, Some([0.1, 0.2, 0.3]));
        assert_eq!(
            report.network,
            Some(NetworkCounters {
                received: 10,
                sent: 20
            })
        );
        assert_eq!(
            report.disk_io,
            Some(DiskCounters {
                read: 7 * 512,
                written: 11 * 512
            })
        );
        let mounts = report.filesystems.unwrap();
        let names = mounts
            .iter()
            .map(|entry| entry.mount.as_str())
            .collect::<Vec<_>>();
        assert_eq!(names, ["/mnt/First Mount", "/proc unrelated", "/proc-sim"]);
        let temperatures = report.temperatures.unwrap();
        assert_eq!(temperatures[0].label, "coretemp Package 0");
        assert!(temperatures[1].label.is_empty());
    }

    #[test]
    #[ignore = "manual release benchmark for full Linux monitoring reports"]
    fn full_linux_report_benchmark() {
        use std::{
            fmt::Write as _,
            hint::black_box,
            io::Write as _,
            time::{Duration, Instant},
        };

        for rows in [2, 128] {
            let mut frame = String::from(FRAME);
            writeln!(frame, "@@df").unwrap();
            for index in 0..rows {
                for mount in ["Primary", "Duplicate"] {
                    writeln!(
                        frame,
                        "/dev/probe{index} 1000 200 300 67% /mnt/{mount} Mount {index}"
                    )
                    .unwrap();
                }
            }
            writeln!(frame, "@@netdev").unwrap();
            for index in 0..rows {
                writeln!(frame, "eth{index}: 10 1 2 3 4 5 6 7 20 9 10 11 12 13 14 15").unwrap();
            }
            let mut timings = [Duration::ZERO; 7];
            for elapsed in &mut timings {
                let start = Instant::now();
                for _ in 0..4_000 {
                    let reading = black_box(parse(black_box(&frame)));
                    assert_eq!(reading.filesystems.unwrap().len(), rows + 2);
                    assert_eq!(reading.network.unwrap().sent, 20 * rows as u64);
                }
                *elapsed = start.elapsed();
            }
            timings.sort_unstable();
            writeln!(
                std::io::stderr(),
                "{rows} rows, {:.2} µs per report",
                timings[3].as_secs_f64() * 250.
            )
            .unwrap();
        }
    }

    #[test]
    fn whole_disks_are_recognised_without_sys() {
        let none = HashSet::new();
        for disk in ["sda", "vdb", "xvda", "nvme0n1", "mmcblk0"] {
            assert!(physical_disk(disk, &none), "{disk}");
        }
        for partition in ["sda1", "nvme0n1p2", "mmcblk0p1", "dm-0", "loop3", "zram0"] {
            assert!(!physical_disk(partition, &none), "{partition}");
        }
    }
}
