//! One running collection script and the readings it prints.

use std::{collections::VecDeque, time::Duration};

use nocterm_session::{ExecError, ExecOutput, HostExec};

use crate::{MetricSet, Platform, Reading, frame::FrameReader};

const MAX_PENDING: usize = 32;

/// A collection script running on a host. Dropping it stops the script.
pub struct Watch {
    platform: Platform,
    output: ExecOutput,
    frames: FrameReader,
    pending: VecDeque<Reading>,
}

impl Watch {
    /// Starts watching `metrics`, a frame every `interval`.
    pub async fn start(
        exec: &dyn HostExec,
        platform: Platform,
        metrics: MetricSet,
        interval: Duration,
    ) -> Result<Self, ExecError> {
        let request = platform
            .watch_request(metrics, interval)
            .ok_or(ExecError::Unsupported)?;
        let output = exec.exec(request).await?;
        Ok(Self {
            platform,
            output,
            frames: FrameReader::default(),
            pending: VecDeque::new(),
        })
    }

    /// The next reading, or `None` once the script has ended.
    pub async fn next(&mut self) -> Option<Reading> {
        loop {
            if let Some(frame) = self.pending.pop_front() {
                return Some(frame);
            }
            let chunk = self.output.next().await?;
            let platform = &self.platform;
            let pending = &mut self.pending;
            self.frames.push(&chunk, |frame| {
                // Keep the most recent readings after a burst. Frames are
                // parsed and released individually, rather than accumulated.
                if pending.len() == MAX_PENDING {
                    pending.pop_front();
                }
                pending.push_back(platform.parse(frame));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::MonitorMetric;

    use super::*;
    use nocterm_session::testing::FakeExec;

    #[test]
    fn a_large_chunk_keeps_only_recent_readings() {
        let text = (0..10_000)
            .map(|uptime| format!("@@uptime\n{uptime}\n@@end\n"))
            .collect::<String>();
        let exec = FakeExec::new(vec![("sh", Ok((&text, 0, "")))]);
        futures::executor::block_on(async {
            let mut watch = Watch::start(
                &exec,
                Platform::Linux,
                MetricSet::all(),
                Duration::from_secs(5),
            )
            .await
            .unwrap();
            assert_eq!(watch.next().await.unwrap().uptime, Some(9968.0));
            for expected in 9969..10_000 {
                assert_eq!(
                    watch.next().await.unwrap().uptime,
                    Some(f64::from(expected))
                );
            }
            assert!(watch.next().await.is_none());
        });
    }

    #[test]
    fn readings_follow_the_frames() {
        let exec = FakeExec::new(vec![(
            "sh",
            Ok(("@@uptime\n10.0\n@@end\n@@uptime\n11.0\n@@end\n", 0, "")),
        )]);
        futures::executor::block_on(async {
            let metrics = [MonitorMetric::Uptime].iter().collect();
            let mut watch = Watch::start(&exec, Platform::Linux, metrics, Duration::from_secs(5))
                .await
                .unwrap();
            assert_eq!(watch.next().await.unwrap().uptime, Some(10.0));
            assert_eq!(watch.next().await.unwrap().uptime, Some(11.0));
            assert_eq!(watch.next().await, None);
        });
        let unsupported = futures::executor::block_on(Watch::start(
            &exec,
            Platform::Unsupported("Darwin".into()),
            MetricSet::all(),
            Duration::from_secs(5),
        ));
        assert!(matches!(unsupported, Err(ExecError::Unsupported)));
    }

    #[test]
    #[ignore = "manual release benchmark for monitor stream decoding"]
    fn host_frame_decoding_benchmark() {
        use std::{fmt::Write as _, hint::black_box, io::Write as _, time::Instant};

        const BATCH: usize = 32;
        const REPEATS: usize = 200;
        for cores in [0, 12, 128, 512] {
            let mut frame = "@@uptime\n10.25\n@@stat\ncpu 100 0 100 700 100 0 0 0\n".to_owned();
            for core in 0..cores {
                writeln!(frame, "cpu{core} 50 0 50 350 50 0 0 0").unwrap();
            }
            frame.push_str("@@meminfo\nMemTotal: 32000\nMemAvailable: 16000\n@@end\n");
            let bytes = frame.repeat(BATCH);
            let mut timings = [Duration::ZERO; 7];
            for timing in &mut timings {
                let start = Instant::now();
                for _ in 0..REPEATS {
                    let exec = FakeExec::new(vec![("sh", Ok((&bytes, 0, "")))]);
                    futures::executor::block_on(async {
                        let mut watch = Watch::start(
                            &exec,
                            Platform::Linux,
                            MetricSet::all(),
                            Duration::from_secs(1),
                        )
                        .await
                        .unwrap();
                        for _ in 0..BATCH {
                            let reading = black_box(watch.next().await.unwrap());
                            assert_eq!(reading.cpu.unwrap().busy, 200);
                            assert_eq!(reading.memory, Some((32_768_000, 16_384_000)));
                            assert_eq!(reading.cores.as_ref().map_or(0, Vec::len), cores);
                        }
                        assert!(watch.next().await.is_none());
                    });
                }
                *timing = start.elapsed();
            }
            timings.sort_unstable();
            let us_per_frame = timings[3].as_secs_f64() * 1_000_000.0 / (BATCH * REPEATS) as f64;
            writeln!(
                std::io::stderr(),
                "{cores:3} cores, {:5} bytes, {us_per_frame:.2} µs/frame",
                frame.len()
            )
            .unwrap();
        }
    }
}
