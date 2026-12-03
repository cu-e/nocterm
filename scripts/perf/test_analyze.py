import unittest

from analyze import foreground_samples, gpu_intervals, read_events, summarize


class TraceAnalysisTests(unittest.TestCase):
    def test_only_marked_frames_on_the_requested_process_count(self):
        events = list(read_events("""\
0.90 buffer 15 521
1.00 mark 9 1
1.05 buffer 15 521
1.100 scroll 99 0
1.200 callback 15 20
1.203 buffer 15 521
1.205 buffer 15 999
1.206 buffer 11 521
1.209 callback 15 21
1.212 buffer 15 521
1.230 buffer 15 521
1.95 buffer 15 521
2.00 mark 9 0
""".splitlines()))
        samples = list(foreground_samples("""\
       baseline 521/521 1.201000: cpu-clock:u: abc first (/tmp/bin)
       baseline 521/888 1.218000: cpu-clock:u: abc worker (/tmp/bin)
       baseline 999/999 1.219000: cpu-clock:u: abc other (/tmp/bin)
       baseline 521/521 1.250000: cpu-clock:u: def first (/tmp/bin)
       baseline 521/521 2.100000: cpu-clock:u: abc unmarked (/tmp/bin)
""".splitlines(), 521))
        result, = summarize(events, samples, 521, 0.09, 0.09)
        self.assertEqual(result["surface"], 15)
        self.assertAlmostEqual(result["commits_per_second"], 3 / 0.82)
        self.assertAlmostEqual(result["input_per_second"], 1 / 0.82)
        self.assertAlmostEqual(result["p50_gap_ms"], 13.5)
        self.assertAlmostEqual(result["p95_gap_ms"], 18)
        self.assertAlmostEqual(result["p95_callback_ms"], 3)
        self.assertEqual(result["foreground_samples"], {"first": 2})
        auxiliary, = summarize(events, samples, 521, 0, 0, surface=11)
        self.assertIsNone(auxiliary["p95_gap_ms"])
        self.assertIsNone(auxiliary["p95_callback_ms"])

    def test_unclosed_workload_cannot_produce_a_summary(self):
        events = list(read_events(["0.90 buffer 15 521", "1.00 mark 9 1"]))
        with self.assertRaisesRegex(ValueError, "unclosed workload"):
            list(summarize(events, [], 521, 0, 0))

    def test_gpu_scene_and_real_copy_intervals_are_aggregated_by_mode(self):
        samples = [
            "INFO nocterm_gpu_timing: mode=full scene_ns=1650000 present_copy=false "
            "copy_ns=18010 readback_age_us=6400",
            "INFO nocterm_gpu_timing: mode=partial scene_ns=380000 present_copy=true "
            "copy_ns=222000 readback_age_us=6800",
            "INFO nocterm_gpu_timing: mode=partial scene_ns=720000 present_copy=true "
            "copy_ns=320000 readback_age_us=7700",
            "WARN wgpu: Could not read back GPU timestamps",
        ]
        scenes, copies = gpu_intervals(samples)
        self.assertEqual(scenes, {"full": [1.65], "partial": [0.38, 0.72]})
        self.assertEqual(copies, {"partial": [0.222, 0.32]})

    def test_gpu_intervals_accept_default_colorized_application_logs(self):
        log = (
            "\x1b[2m2026-11-27T11:49:00Z\x1b[0m \x1b[32m INFO\x1b[0m "
            "\x1b[2mnocterm_gpu_timing\x1b[0m\x1b[2m:\x1b[0m "
            "mode=full scene_ns=1878028 present_copy=false copy_ns=7494 readback_age_us=6915"
        )
        self.assertEqual(gpu_intervals([log]), ({"full": [1.878028]}, {}))


if __name__ == "__main__":
    unittest.main()
