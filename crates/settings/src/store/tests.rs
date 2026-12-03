use std::fs;

use super::*;
use crate::fixtures::{Agent, Agents, Monitor, Terminal, registered};

fn file() -> (tempfile::TempDir, SettingsFile) {
    let directory = tempfile::tempdir().unwrap();
    let file = SettingsFile::new(directory.path().join("settings.toml"));
    (directory, file)
}

fn load(file: &SettingsFile) -> SettingsDocument {
    registered(file.load().unwrap())
}

#[test]
fn missing_file_loads_the_defaults() {
    let (_directory, file) = file();
    let document = load(&file);
    assert_eq!(document.get::<Terminal>(), &Terminal::default());
    assert!(document.errors().is_empty());
}

#[test]
#[ignore = "settings performance fixture; run alone in both builds"]
fn measure_settings_snapshot_clones() {
    use std::{fmt::Write as _, hint::black_box, io::Write as _, time::Instant};

    let (_directory, file) = file();
    let value = "x".repeat(256);
    for count in [16, 512, 4096] {
        let mut text = String::from("[future]\n");
        for index in 0..count {
            writeln!(text, "key{index} = \"{value}\"").unwrap();
        }
        fs::write(file.path(), &text).unwrap();
        let snapshot = load(&file);
        assert_eq!(snapshot.errors()[0].key, "future");

        let start = Instant::now();
        for _ in 0..500 {
            black_box(black_box(&snapshot).clone());
        }
        writeln!(
            std::io::stdout().lock(),
            "{} bytes, 500 clones: {:.3} ms",
            text.len(),
            start.elapsed().as_secs_f64() * 1_000.,
        )
        .unwrap();
    }
}

#[test]
#[ignore = "durable settings publication fixture; run alone in both builds"]
fn measure_settings_publication_with_unowned_tables() {
    use std::{fmt::Write as _, io::Write as _, time::Instant};

    let value = "x".repeat(256);
    for (kind, has_values) in [("values", true), ("comments", false)] {
        for count in [16, 512, 4096] {
            let (_directory, file) = file();
            let mut unowned = String::from("[future]\n");
            for index in 0..count {
                if has_values {
                    writeln!(unowned, "key{index} = \"{value}\"").unwrap();
                } else {
                    writeln!(unowned, "# {value}").unwrap();
                }
            }
            unowned.push_str("enabled = true\n");
            fs::write(file.path(), &unowned).unwrap();
            let mut document = load(&file);
            let mut samples = Vec::with_capacity(12);
            for step in 1_u8..=12 {
                document.update::<Terminal>(|terminal| {
                    terminal.font_size = Some(14. + f32::from(step))
                });
                let start = Instant::now();
                file.save(&document).unwrap();
                samples.push(start.elapsed().as_micros());
            }
            assert!(
                fs::read_to_string(file.path())
                    .unwrap()
                    .starts_with(&unowned)
            );
            assert_eq!(load(&file).get::<Terminal>().font_size, Some(26.));
            writeln!(
                std::io::stdout().lock(),
                "{kind}, {} bytes, twelve durable saves in µs {samples:?}",
                unowned.len(),
            )
            .unwrap();
        }
    }
}

#[test]
fn only_changed_settings_are_written() {
    let (_directory, file) = file();
    let mut document = load(&file);
    document.update::<Terminal>(|terminal| {
        terminal.cursor_shape = "underline".into();
        terminal.font_size = Some(15.0);
    });

    file.save(&document).unwrap();

    assert_eq!(
        fs::read_to_string(file.path()).unwrap(),
        "[terminal]\ncursor_shape = \"underline\"\nfont_size = 15.0\n"
    );
    assert_eq!(load(&file), document);
}

#[test]
fn restoring_a_default_removes_it_from_the_file() {
    let (_directory, file) = file();
    let mut document = load(&file);
    document.update::<Terminal>(|terminal| terminal.copy_on_select = true);
    file.save(&document).unwrap();

    document.set(Terminal::default());
    file.save(&document).unwrap();

    assert_eq!(fs::read_to_string(file.path()).unwrap(), "");
}

#[test]
fn saving_keeps_the_users_comments() {
    let (_directory, file) = file();
    fs::write(
        file.path(),
        "[terminal]\n# Easier on the eyes.\nfont_size = 15.0\n",
    )
    .unwrap();
    let mut document = load(&file);
    document.update::<Terminal>(|terminal| terminal.font_size = Some(16.0));

    file.save(&document).unwrap();

    assert_eq!(
        fs::read_to_string(file.path()).unwrap(),
        "[terminal]\n# Easier on the eyes.\nfont_size = 16.0\n"
    );
}

#[test]
fn nested_tables_are_written_without_their_defaults() {
    let (_directory, file) = file();
    let mut document = load(&file);
    document.update::<Agents>(|ai| {
        ai.agents.insert(
            "hermes".into(),
            Agent {
                enabled: false,
                ..Agent::default()
            },
        );
        ai.agents.insert(
            "mine".into(),
            Agent {
                command: Some("/opt/mine".into()),
                ..Agent::default()
            },
        );
    });

    file.save(&document).unwrap();

    assert_eq!(
        fs::read_to_string(file.path()).unwrap(),
        "[ai.agents.hermes]\nenabled = false\n\n[ai.agents.mine]\ncommand = \"/opt/mine\"\n"
    );
    assert_eq!(load(&file), document);
}

#[test]
fn loading_sanitizes_out_of_range_values() {
    let (_directory, file) = file();
    fs::write(file.path(), "[terminal]\nfont_size = 1.0\n").unwrap();

    assert_eq!(load(&file).get::<Terminal>().font_size, Some(6.0));
}

#[test]
fn a_broken_section_falls_back_alone_and_survives_saving() {
    let (_directory, file) = file();
    let broken = "[monitor]\n# Mine.\ninterval_secs = 5\nintervall = 3\n";
    fs::write(
        file.path(),
        format!("[terminal]\nfont_size = 15.0\n\n{broken}\n[future]\nflag = true\n"),
    )
    .unwrap();

    let mut document = load(&file);
    assert_eq!(document.get::<Terminal>().font_size, Some(15.0));
    assert_eq!(document.get::<Monitor>(), &Monitor::default());
    let errors = document.errors();
    let keys: Vec<_> = errors.iter().map(|error| error.key.as_str()).collect();
    assert_eq!(keys, ["future", "monitor"]);
    assert!(errors[1].error.contains("intervall"), "{}", errors[1]);

    document.update::<Terminal>(|terminal| terminal.font_size = Some(16.0));
    file.save(&document).unwrap();
    let text = fs::read_to_string(file.path()).unwrap();
    assert!(text.contains("font_size = 16.0"), "{text}");
    assert!(text.contains(broken), "{text}");
    assert!(text.contains("[future]\nflag = true"), "{text}");
    assert_eq!(load(&file).errors().len(), 2);
}

#[test]
fn changing_a_broken_section_rewrites_it() {
    let (_directory, file) = file();
    fs::write(file.path(), "[terminal]\nfont_szie = 15.0\n").unwrap();
    let mut document = load(&file);
    assert_eq!(document.errors().len(), 1);

    document.update::<Terminal>(|terminal| terminal.copy_on_select = true);
    assert!(document.errors().is_empty());
    file.save(&document).unwrap();

    assert_eq!(
        fs::read_to_string(file.path()).unwrap(),
        "[terminal]\ncopy_on_select = true\n"
    );
    assert!(load(&file).errors().is_empty());
}

#[test]
fn a_table_changed_on_disk_that_nothing_claims_is_kept() {
    let (_directory, file) = file();
    fs::write(file.path(), "[future]\nflag = true\n").unwrap();
    let mut document = load(&file);
    fs::write(file.path(), "[future]\nflag = false\n").unwrap();

    document.update::<Monitor>(|monitor| monitor.interval_secs = 9);
    file.save(&document).unwrap();

    let text = fs::read_to_string(file.path()).unwrap();
    assert!(text.contains("flag = false"), "{text}");
    assert!(text.contains("interval_secs = 9"), "{text}");
}

#[test]
fn a_file_that_is_not_toml_is_an_error() {
    let (_directory, file) = file();
    fs::write(file.path(), "[terminal\n").unwrap();
    assert!(file.load().is_err());
}

#[test]
fn a_second_settings_owner_reports_conflict_instead_of_losing_a_parallel_edit() {
    let (_directory, first) = file();
    let second = SettingsFile::new(first.path());
    let mut a = load(&first);
    let mut b = load(&second);
    a.update::<Terminal>(|terminal| terminal.copy_on_select = true);
    b.update::<Monitor>(|monitor| monitor.interval_secs = 9);
    first.save(&a).unwrap();
    assert!(matches!(
        second.save(&b),
        Err(PersistError::Conflict { .. })
    ));
    assert!(load(&first).get::<Terminal>().copy_on_select);
}

#[test]
#[ignore = "release profile of registered typed settings snapshots and unrelated edits"]
fn measure_registered_settings_snapshots() {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let count = std::env::var("NOCTERM_PROFILE_TYPED_ROWS")
        .map_or(Ok(512), |value| value.parse::<usize>())
        .unwrap();
    assert!(count <= 4096);
    let mut document = registered(SettingsDocument::default());
    document.set(Agents {
        agents: (0..count)
            .map(|index| {
                (
                    format!("agent-{index:04}"),
                    Agent {
                        command: Some(format!("/opt/profile/{}-{index}", "x".repeat(128))),
                        ..Default::default()
                    },
                )
            })
            .collect(),
    });
    let mut clones = Vec::new();
    let mut edits = Vec::new();
    for _ in 0..7 {
        let start = Instant::now();
        for _ in 0..128 {
            black_box(black_box(&document).clone());
        }
        clones.push(start.elapsed());
        let start = Instant::now();
        for step in 0..128 {
            let mut candidate = black_box(&document).clone();
            assert!(candidate.update::<Monitor>(|monitor| monitor.interval_secs = 3 + step));
            assert_ne!(candidate, document);
            black_box(candidate);
        }
        edits.push(start.elapsed());
    }
    assert_eq!(document.get::<Agents>().agents.len(), count);
    assert_eq!(document.get::<Monitor>(), &Monitor::default());
    clones.sort_unstable();
    edits.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "typed_rows={count} clone_p50={:?} clone_max={:?} edits_p50={:?} edits_max={:?}",
        clones[3],
        clones[6],
        edits[3],
        edits[6]
    )
    .unwrap();
}
