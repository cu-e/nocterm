#!/usr/bin/env python3
"""Summarize marked Wayland runs with optional userspace perf samples."""

import argparse
from collections import Counter
from dataclasses import dataclass
from math import ceil
from pathlib import Path
import re
from statistics import median


SAMPLE = re.compile(
    r"^\s*\S+\s+(\d+)/(\d+)\s+(\d+\.\d+): cpu-clock:u:"
    r"\s+\S+\s+(.+) \([^()]*\)$"
)
GPU_SAMPLE = re.compile(
    r"\bnocterm_gpu_timing:\s+mode=(\w+) scene_ns=(\d+) "
    r"present_copy=(true|false) copy_ns=(\d+)\b"
)
ANSI_STYLE = re.compile(r"\x1b\[[0-9;]*m")


@dataclass(frozen=True)
class Event:
    time: float
    kind: str
    key: int
    value: int


def read_events(lines):
    for line in lines:
        time, kind, key, value, *_ = line.split()
        yield Event(float(time), kind, int(key), int(value))


def mark_windows(events, warmup, cooldown):
    starts = {}
    for event in events:
        if event.kind != "mark":
            continue
        if event.value == 1:
            if event.key in starts:
                raise ValueError(f"overlapping starts for workload {event.key}")
            starts[event.key] = event.time
        elif event.value == 0 and event.key in starts:
            start = starts.pop(event.key) + warmup
            end = event.time - cooldown
            if start >= end:
                raise ValueError(f"workload {event.key} is shorter than the excluded time")
            yield event.key, start, end
    if starts:
        raise ValueError(f"unclosed workload markers: {sorted(starts)}")


def foreground_samples(lines, pid):
    for line in lines:
        match = SAMPLE.match(line)
        if match:
            process, thread, time, symbol = match.groups()
            if int(process) == pid and process == thread:
                yield float(time), symbol


def gpu_intervals(lines):
    scenes = {}
    copies = {}
    for line in lines:
        if match := GPU_SAMPLE.search(ANSI_STYLE.sub("", line)):
            mode, scene, did_copy, copy = match.groups()
            scenes.setdefault(mode, []).append(int(scene) / 1_000_000)
            if did_copy == "true":
                copies.setdefault(mode, []).append(int(copy) / 1_000_000)
    return scenes, copies


def p95(values):
    return sorted(values)[ceil(0.95 * len(values)) - 1] if values else None


def callback_delays(events, pid, surface):
    pending = None
    for event in events:
        if event.key != surface:
            continue
        if event.kind == "callback":
            pending = event.time
        elif event.kind == "buffer" and event.value == pid and pending is not None:
            yield (event.time - pending) * 1000
            pending = None


def summarize(events, samples, pid, warmup, cooldown, surface=None):
    windows = list(mark_windows(events, warmup, cooldown))
    if not windows:
        raise ValueError("no completed workloads")
    surfaces = Counter(event.key for event in events if event.kind == "buffer" and event.value == pid)
    if not surfaces:
        raise ValueError(f"no buffer commits for PID {pid}")
    if surface is None:
        # The main surface normally presents more often than decoration or popup surfaces.
        surface, _ = surfaces.most_common(1)[0]
    elif surface not in surfaces:
        raise ValueError(f"surface {surface} has no buffer commits for PID {pid}")
    for key, start, end in windows:
        section = [event for event in events if start <= event.time <= end]
        commits = [
            event.time for event in section
            if event.kind == "buffer" and event.key == surface and event.value == pid
        ]
        gaps = [(b - a) * 1000 for a, b in zip(commits, commits[1:])]
        input_count = sum(event.kind in {"move", "scroll", "key", "button"} for event in section)
        counts = Counter(symbol for time, symbol in samples if start <= time <= end)
        yield {
            "workload": key,
            "surface": surface,
            "input_per_second": input_count / (end - start),
            "commits_per_second": len(commits) / (end - start),
            "p50_gap_ms": median(gaps) if gaps else None,
            "p95_gap_ms": p95(gaps),
            "p95_callback_ms": p95(list(callback_delays(section, pid, surface))),
            "foreground_samples": counts,
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path, help="monotonic Weston marker and buffer log")
    parser.add_argument("--pid", required=True, type=int, help="isolated Nocterm PID from the run")
    parser.add_argument("--surface", type=int, help="select a surface with this object ID")
    parser.add_argument("--samples", type=Path, help="userspace cpu-clock perf script output")
    parser.add_argument("--gpu-log", type=Path, help="summarize separate GPU timing log")
    parser.add_argument("--warmup", type=float, default=0.18, help="seconds skipped after each mark")
    parser.add_argument("--cooldown", type=float, default=0.08, help="seconds skipped before each end")
    args = parser.parse_args()
    if args.warmup < 0 or args.cooldown < 0:
        parser.error("excluded times must be nonnegative")
    try:
        with args.trace.open() as trace:
            events = list(read_events(trace))
        samples = []
        if args.samples:
            with args.samples.open() as profile:
                samples = list(foreground_samples(profile, args.pid))
        for result in summarize(events, samples, args.pid, args.warmup, args.cooldown, args.surface):
            counts = result["foreground_samples"]
            print(
                f"{result['workload']} surface={result['surface']} "
                f"input={result['input_per_second']:.1f}/s "
                f"commits={result['commits_per_second']:.1f}/s "
                f"p50 gap={milliseconds(result['p50_gap_ms'])} "
                f"p95 gap={milliseconds(result['p95_gap_ms'])} "
                f"p95 callback-to-commit={milliseconds(result['p95_callback_ms'])} "
                f"foreground samples={counts.total()}"
            )
            for symbol, count in counts.most_common(10):
                print(f"  {count:4d}  {symbol}")
        if args.gpu_log:
            with args.gpu_log.open() as gpu_log:
                scenes, copies = gpu_intervals(gpu_log)
            if not scenes:
                raise ValueError("no GPU timing samples")
            for stage, groups in (("scene", scenes), ("present copy", copies)):
                for mode, times in sorted(groups.items()):
                    print(
                        f"GPU {stage} {mode} samples={len(times)} "
                        f"p50={milliseconds(median(times))} p95={milliseconds(p95(times))}"
                    )
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


def milliseconds(value):
    return f"{value:.2f} ms" if value is not None else "unavailable"


if __name__ == "__main__":
    main()
