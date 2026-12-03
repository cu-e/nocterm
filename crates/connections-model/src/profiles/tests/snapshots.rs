use super::{Profiles, profile};

#[test]
fn a_catalog_edit_preserves_previously_captured_rows_and_their_order() {
    let mut catalog = Profiles::default();
    let mut build = profile("Build", "build.local", Some("Work"));
    build.description = "large profile field".repeat(2048);
    let pi = profile("Pi", "pi.local", None);
    catalog.upsert(build.clone());
    catalog.upsert(pi.clone());
    let captured = catalog.clone();
    let original = toml::to_string(&captured).unwrap();

    catalog.place(build.id, Some("Lab".into()), None).unwrap();
    catalog.rename_group("Lab", "Personal");
    let removed = catalog.remove(build.id).unwrap();
    assert_eq!(removed.group.as_deref(), Some("Personal"));
    assert_eq!(removed.description, build.description);
    assert!(catalog.iter().eq([&pi]));
    assert!(captured.iter().eq([&build, &pi]));
    assert_eq!(toml::to_string(&captured).unwrap(), original);
    assert_eq!(toml::from_str::<Profiles>(&original).unwrap(), captured);
}

#[test]
#[ignore = "manual release benchmark"]
fn measure_cloning_a_catalog_with_large_profile_fields() {
    use std::{hint::black_box, io::Write, time::Instant};

    let mut catalog = Profiles::default();
    for index in 0..256 {
        let mut row = profile(&format!("host-{index:04}"), "machine.local", None);
        row.description = "a".repeat(48 * 1024);
        catalog.upsert(row);
    }
    let start = Instant::now();
    for _ in 0..500 {
        black_box(black_box(&catalog).clone());
    }
    let elapsed = start.elapsed();
    assert!(catalog.iter().all(|row| row.description.len() == 48 * 1024));
    writeln!(
        std::io::stdout().lock(),
        "500 snapshots of 256 profiles: {elapsed:?}"
    )
    .unwrap();
}
