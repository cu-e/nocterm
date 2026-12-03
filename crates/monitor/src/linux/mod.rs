//! Linux hosts: a POSIX `sh` script reading `/proc` and `/sys`.
//!
//! The script travels on standard input to `sh -s`, so it runs the same
//! under any login shell (bash, zsh, fish, busybox). It uses shell builtins
//! except for `sleep` and, when disk space is requested, `df` with `timeout`.

mod parse;

use std::{fmt::Write as _, time::Duration};

use crate::MonitorMetric;
use nocterm_session::ExecRequest;

pub(crate) use parse::parse;

use crate::MetricSet;

/// The watch request for `metrics`, printing a frame every `interval`.
pub(crate) fn request(metrics: MetricSet, interval: Duration) -> ExecRequest {
    ExecRequest::new("sh")
        .arg("-s")
        .stdin(script(metrics, interval))
}

/// Host details, printed by the first frame only.
const HOST: &str = r#"if [ -n "$H" ]; then
printf '@@host\n'
read -r v </proc/sys/kernel/hostname && printf 'hostname %s\n' "$v"
read -r v </proc/sys/kernel/osrelease && printf 'kernel %s\n' "$v"
[ -r /etc/os-release ] && while IFS='=' read -r k v; do [ "$k" = PRETTY_NAME ] && printf 'os %s\n' "$v"; done </etc/os-release
while IFS=: read -r k v; do case $k in 'model name'*|Model*|Hardware*) printf 'cpu %s\n' "$v"; break;; esac; done </proc/cpuinfo
fi
"#;

const STAT: &str = r#"printf '@@stat\n'
while read -r n r; do case $n in cpu*) printf '%s %s\n' "$n" "$r";; *) break;; esac; done </proc/stat
"#;

const CPU_TOTAL: &str = r#"printf '@@stat\n'
read -r n r </proc/stat && [ "$n" = cpu ] && printf '%s %s\n' "$n" "$r"
"#;

// Linux reports each counter once near the top. Older kernels without
// MemAvailable and partial sources still scan to EOF for the available fields.
const MEMINFO: &str = r#"rows='@@meminfo
'
seen=0
while read -r k v _; do
case $k in
MemTotal:) bit=1;;
MemFree:) bit=2;;
MemAvailable:) bit=4;;
Buffers:) bit=8;;
Cached:) bit=16;;
SwapTotal:) bit=32;;
SwapFree:) bit=64;;
*) continue;;
esac
case $v in ''|*[!0-9]*) continue;; esac
# Flush repeated fields so the output buffer holds at most seven rows.
if [ "$((seen & bit))" -ne 0 ]; then
printf '%s' "$rows"
rows=
fi
rows=$rows$k" "$v'
'
seen=$((seen | bit))
[ "$seen" -ne 127 ] || break
done </proc/meminfo
printf '%s' "$rows"
"#;

const LOADAVG: &str = r#"printf '@@loadavg\n'
read -r a b c _ </proc/loadavg && printf '%s %s %s\n' "$a" "$b" "$c"
"#;

// Block reads avoid repeatedly traversing the proc file for individual lines.
const NETDEV: &str = r#"printf '@@netdev\n'
if [ -n "${BASH_VERSION:-}" ] && command -v mapfile >/dev/null; then
net_ifs=$IFS
IFS='
'
net_skip=2
while mapfile -t -n 64 -s "$net_skip" net_rows && [ "${#net_rows[@]}" -ne 0 ]; do
printf '%s\n' "${net_rows[*]}"
net_skip=0
done </proc/net/dev
IFS=$net_ifs
unset net_rows
else
{ read -r _; read -r _; while read -r l; do printf '%s\n' "$l"; done; } </proc/net/dev
fi
"#;

const DISKSTATS: &str = r#"printf '@@blocks\n'
for d in /sys/block/*; do [ -e "$d" ] && printf '%s\n' "${d##*/}"; done
printf '@@diskstats\n'
while read -r l; do printf '%s\n' "$l"; done </proc/diskstats
"#;

// `df -l` keeps network mounts out (they may hang); busybox lacks it.
const DF: &str = r#"printf '@@df\n'
$T df -kPl 2>/dev/null || $T df -kP
"#;

// Batch the rows so reads that wait for a driver don't wake the reader one by one.
const TEMP: &str = r#"temp_rows='@@temp
'
s=
for h in /sys/class/hwmon/hwmon*; do
[ -r "$h/name" ] || continue
read -r n <"$h/name"
for t in "$h"/temp*_input; do
read -r v <"$t" || continue
l=; read -r l <"${t%_input}_label"
temp_rows=$temp_rows"$v $n $l"'
'
s=1
if [ "${#temp_rows}" -ge 1024 ]; then
printf '%s' "$temp_rows"
temp_rows=
fi
done
done
printf '%s' "$temp_rows"
if [ -z "$s" ]; then
for z in /sys/class/thermal/thermal_zone*; do
[ -r "$z/temp" ] && read -r v <"$z/temp" && read -r n <"$z/type" && printf '%s %s\n' "$v" "$n"
done
fi
"#;

fn script(metrics: MetricSet, interval: Duration) -> String {
    let mut frame =
        String::from("printf '@@uptime\\n'\nread -r u _ </proc/uptime && printf '%s\\n' \"$u\"\n");
    frame.push_str(HOST);
    if metrics.contains(MonitorMetric::Cores) {
        frame.push_str(STAT);
    } else if metrics.contains(MonitorMetric::Cpu) {
        frame.push_str(CPU_TOTAL);
    }
    let sections = [
        (&[MonitorMetric::Memory, MonitorMetric::Swap][..], MEMINFO),
        (&[MonitorMetric::Load], LOADAVG),
        (&[MonitorMetric::Network], NETDEV),
        (&[MonitorMetric::DiskIo], DISKSTATS),
        (&[MonitorMetric::Disks], DF),
        (&[MonitorMetric::Temperature], TEMP),
    ];
    for (wanted, section) in sections {
        if metrics.any(wanted) {
            frame.push_str(section);
        }
    }

    // One braced group, parsed whole before it runs: nothing it starts can
    // read the rest of the script from standard input.
    let mut script = String::from(
        "{\nexec </dev/null 2>/dev/null\nexport LC_ALL=C\n\
         T=; command -v timeout >/dev/null && T='timeout 5'\nf() {\n",
    );
    script.push_str(&frame);
    // A failed write means the reader is gone, even where SIGPIPE is ignored.
    script.push_str("printf '@@end\\n' || exit\n}\n");
    // A quick second frame gives the first loads and rates within a second.
    let _ = write!(
        script,
        "H=1; f; H=; sleep 1\nwhile :; do f; sleep {}; done\n}}\n",
        interval.as_secs().max(1)
    );
    script
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_requested_sections_are_read() {
        let metrics: MetricSet = [MonitorMetric::Cpu, MonitorMetric::Memory].iter().collect();
        let script = script(metrics, Duration::from_secs(30));
        assert!(script.contains("@@stat"));
        assert!(script.contains("@@meminfo"));
        assert!(!script.contains("@@df"));
        assert!(!script.contains("@@temp"));
        assert!(!script.contains("@@netdev"));
        assert!(script.contains("sleep 30; done"));
    }

    #[cfg(target_os = "linux")]
    fn collect_two_frames(metrics: MetricSet) -> Vec<crate::Reading> {
        let script = script(metrics, Duration::from_secs(1));
        // Two frames: stop the endless loop after the first sleep.
        let script = script.replacen("H=1; f; H=; sleep 1", "H=1; f; H=; f; exit", 1);
        let output = execute_script(&script);
        let frames: Vec<_> = output
            .split("@@end\n")
            .filter(|frame| !frame.is_empty())
            .map(parse)
            .collect();
        assert_eq!(frames.len(), 2, "{output}");
        frames
    }

    #[cfg(target_os = "linux")]
    fn execute_script(script: &str) -> String {
        use std::process::{Command, Stdio};
        let output = Command::new("sh")
            .arg("-c")
            .arg(script)
            .stdout(Stdio::piped())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn memory_and_swap_readings_support_legacy_and_partial_counter_files() {
        let script = script(
            [MonitorMetric::Memory, MonitorMetric::Swap]
                .into_iter()
                .collect(),
            Duration::from_secs(1),
        )
        .replace(
            "</proc/meminfo",
            "<<'MEMINFO'\nMemFree: 10 kB\nSwapFree: 0 kB\nMemTotal: 500 kB\n\
             MemAvailable: invalid\nCached: 30 kB\nMemFree: 20 kB\nBuffers: 2 kB\n\
             SwapTotal: 60 kB\nMEMINFO",
        )
        .replacen("H=1; f; H=; sleep 1", "f; exit", 1);
        let output = execute_script(&script);
        let reading = parse(output.strip_suffix("@@end\n").unwrap());
        assert_eq!(reading.memory, Some((500 * 1024, 52 * 1024)));
        assert_eq!(reading.swap, Some((60 * 1024, 0)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn network_collection_counts_each_interface_across_multiple_batches() {
        let interfaces = 132;
        let rows = "  eth0: 123 1 2 3 4 5 6 7 456 9 10 11 12 13 14 15\n".repeat(interfaces);
        let fixture = format!(
            "Inter-| Receive | Transmit\n face |bytes packets\n{rows}\
             lo: 900 1 2 3 4 5 6 7 901 9 10 11 12 13 14 15\n"
        );
        let script = script(
            [MonitorMetric::Network].into_iter().collect(),
            Duration::from_secs(1),
        )
        .replace("</proc/net/dev", &format!("<<'NETDEV'\n{fixture}NETDEV"))
        .replacen("H=1; f; H=; sleep 1", "f; exit", 1);
        for script in [script.clone(), format!("unset BASH_VERSION; {script}")] {
            let output = execute_script(&script);
            let reading = parse(output.strip_suffix("@@end\n").unwrap());
            assert_eq!(
                reading.network,
                Some(crate::NetworkCounters {
                    received: 123 * interfaces as u64,
                    sent: 456 * interfaces as u64,
                })
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn thermal_reports_keep_sensor_order_and_use_zones_when_hwmon_disappears() {
        let fixture = r#"fixture=$(mktemp -d) || exit 1
trap 'rm -rf -- "$fixture"' 0
chip="$fixture/hwmon/hwmon0"
zone="$fixture/thermal/thermal_zone0"
mkdir -p "$chip" "$zone" || exit 1
printf 'chip\n' >"$chip/name"
printf '30000\n' >"$zone/temp"
printf 'ACPI zone\n' >"$zone/type"
i=0
while [ "$i" -lt 128 ]; do
key=$(printf 'temp%03d' "$i")
printf '45000\n' >"$chip/${key}_input"
if [ "$i" -lt 127 ]; then
printf 'Sensor %s\n' "$i" >"$chip/${key}_label"
fi
i=$((i+1))
done
"#;
        let collector = script(
            [MonitorMetric::Temperature].into_iter().collect(),
            Duration::from_secs(1),
        )
        .replace("/sys/class/hwmon", "\"$fixture\"/hwmon")
        .replace("/sys/class/thermal", "\"$fixture\"/thermal")
        .replacen(
            "H=1; f; H=; sleep 1",
            "f; mv \"$chip\" \"$fixture\"; f; exit",
            1,
        );
        let output = execute_script(&format!("{fixture}\n{collector}"));
        let mut frames = output.split_terminator("@@end\n").map(parse);
        let sensors = frames.next().unwrap().temperatures.unwrap();
        assert_eq!(sensors.len(), 128);
        for (index, sensor) in sensors[..127].iter().enumerate() {
            assert_eq!(sensor.label, format!("chip Sensor {index}"));
        }
        assert_eq!(sensors[127].label, "chip");
        let zones = frames.next().unwrap().temperatures.unwrap();
        assert_eq!(zones.len(), 1);
        assert_eq!(zones[0].label, "ACPI zone");
        assert_eq!(zones[0].celsius, 30.0);
        assert!(frames.next().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "native thermal collection timing with real Linux sysfs"]
    fn measure_linux_monitor_collecting_temperatures() {
        use std::{io::Write as _, time::Instant};

        let script = script(
            [MonitorMetric::Temperature].into_iter().collect(),
            Duration::from_secs(1),
        )
        .replacen(
            "H=1; f; H=; sleep 1",
            "i=0; while [ \"$i\" -lt 32 ]; do f; i=$((i+1)); done; exit",
            1,
        );
        let started = Instant::now();
        let output = execute_script(&script);
        let elapsed = started.elapsed();
        let count = output
            .split_terminator("@@end\n")
            .map(|report| parse(report).temperatures.unwrap().len())
            .sum::<usize>();
        assert_eq!(output.matches("@@end\n").count(), 32);
        writeln!(
            std::io::stdout().lock(),
            "32 thermal reports, {count} sensor rows, {:.3}ms",
            elapsed.as_secs_f64() * 1_000.
        )
        .unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "native timing measurement with the production shell and real /proc"]
    fn measure_linux_monitor_collecting_frames() {
        use std::{io::Write as _, time::Instant};

        for with_network in [false, true] {
            let mut metrics = vec![MonitorMetric::Cpu, MonitorMetric::Memory];
            if with_network {
                metrics.push(MonitorMetric::Network);
            }
            let script = script(metrics.into_iter().collect(), Duration::from_secs(1));
            let (collector, _) = script.split_once("H=1; f; H=; sleep 1").unwrap();
            let script =
                format!("{collector}i=0\nwhile [ \"$i\" -lt 256 ]; do f; i=$((i+1)); done\n}}");
            let started = Instant::now();
            let output = execute_script(&script);
            let elapsed = started.elapsed();
            let mut count = 0;
            for frame in output.split_terminator("@@end\n") {
                let reading = parse(frame);
                assert!(reading.cpu.is_some() && reading.memory.is_some());
                assert_eq!(reading.network.is_some(), with_network);
                count += 1;
            }
            assert_eq!(count, 256);
            let metrics = if with_network {
                "CPU, memory, network"
            } else {
                "CPU, memory"
            };
            writeln!(
                std::io::stdout().lock(),
                "{metrics}: {count} host samples in {:.3}ms, {} output bytes",
                elapsed.as_secs_f64() * 1_000.,
                output.len()
            )
            .unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cpu_and_memory_watch_reads_only_the_aggregate_cpu_counters() {
        if !std::path::Path::new("/proc/stat").exists() {
            return;
        }
        let metrics = [MonitorMetric::Cpu, MonitorMetric::Memory]
            .into_iter()
            .collect();
        for reading in collect_two_frames(metrics) {
            assert!(reading.cpu.is_some());
            assert!(reading.memory.is_some());
            assert!(reading.cores.is_none());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_script_runs_under_sh_and_parses() {
        if !std::path::Path::new("/proc/stat").exists() {
            return;
        }
        let frames = collect_two_frames(MetricSet::all());
        let first = &frames[0];
        assert!(first.clock.is_some());
        assert!(
            first
                .host
                .as_ref()
                .is_some_and(|host| !host.kernel.is_empty())
        );
        assert!(first.cpu.is_some());
        assert!(!first.cores.as_ref().unwrap().is_empty());
        assert!(first.memory.unwrap().0 > 0);
        assert!(first.load.is_some());
        assert!(first.network.is_some());
        assert!(first.disk_io.is_some());
        assert!(frames[1].host.is_none());
    }
}
