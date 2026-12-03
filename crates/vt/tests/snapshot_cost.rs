use nocterm_vt::{
    CellPoint, Emulator, EmulatorOptions, Frame, SearchDirection, SearchProgress, SelectionKind,
    Side, TermSize,
};
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "run in release mode on a quiet host"]
fn measure_snapshots_of_sparse_and_dense_screens() {
    use std::io::Write as _;

    for (columns, rows) in [(210, 80), (480, 90)] {
        let sparse = format!("prompt\r\n\x1b[3;{columns}Hx");
        let dense =
            format!("{}\r\n", "x".repeat(usize::from(columns) - 1)).repeat(usize::from(rows) - 1);
        let alternate = format!("\x1b[?1049h\x1b[4m \x1b[0m{dense}");
        for (scenario, input) in [
            ("blank", ""),
            ("sparse", sparse.as_str()),
            ("dense", dense.as_str()),
            ("colored erase", "\x1b[44m\x1b[2J"),
            ("grown erase", "\x1b[44m\x1b[2J"),
            ("search and selection", sparse.as_str()),
            ("alternate screen", alternate.as_str()),
        ] {
            let initial_columns = if scenario == "grown erase" {
                columns / 2
            } else {
                columns
            };
            let mut terminal = Emulator::new(
                TermSize::new(initial_columns, rows, 8, 16),
                EmulatorOptions::default(),
            );
            terminal.advance(input.as_bytes());
            if initial_columns != columns {
                terminal.resize(TermSize::new(columns, rows, 8, 16));
            }
            if scenario == "search and selection" {
                terminal.start_selection(
                    SelectionKind::Cells,
                    CellPoint { row: 1, col: 2 },
                    Side::Left,
                );
                assert!(terminal.update_selection(
                    CellPoint {
                        row: 4,
                        col: columns - 5
                    },
                    Side::Right,
                ));
                let mut scan = terminal
                    .search("prompt", SearchDirection::Next, None)
                    .unwrap();
                let SearchProgress::Complete(result) = scan.step(&terminal, 100_000) else {
                    panic!("the sparse viewport should fit the scan budget");
                };
                terminal.show_search_match(result.active.unwrap());
            }
            let mut frame = Frame::default();
            for _ in 0..100 {
                terminal.snapshot(black_box(&mut frame));
            }

            let mut samples = [0; 1024];
            for sample in &mut samples {
                let start = Instant::now();
                black_box(&terminal).snapshot(black_box(&mut frame));
                *sample = start.elapsed().as_nanos();
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{columns}x{rows} {scenario}, snapshot p50/p95 {} / {} ns",
                samples[512],
                samples[972],
            )
            .unwrap();
        }
    }
}
