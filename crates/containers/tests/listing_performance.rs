use nocterm_containers::{decode_containers, decode_images};
use std::{
    hint::black_box,
    io::{self, Write as _},
    time::Instant,
};

#[test]
#[ignore = "manual release benchmark"]
fn measure_large_engine_listings() {
    let count = 4096;
    for docker in [true, false] {
        let (containers, images) = fixture(docker, count);
        let mut samples = (0..7)
            .map(|_| {
                let start = Instant::now();
                let listed = decode_containers(black_box(&containers)).unwrap();
                let container_elapsed = start.elapsed();
                let start = Instant::now();
                let listed_images = decode_images(black_box(&images)).unwrap();
                let image_elapsed = start.elapsed();
                for (index, (container, image)) in listed.iter().zip(&listed_images).enumerate() {
                    assert_eq!(container.name, format!("sample-web-{index}"));
                    assert_eq!(container.project.as_deref(), Some("sample"));
                    assert_eq!(container.service.as_deref(), Some("web"));
                    assert_eq!(container.id, image.id);
                    assert_eq!(image.name(), "alpine:edge");
                    assert_eq!(image.size, "7.8MB");
                }
                assert_eq!((listed.len(), listed_images.len()), (count, count));
                (container_elapsed, image_elapsed)
            })
            .collect::<Vec<_>>();
        samples.sort_unstable_by_key(|sample| sample.0);
        let containers = samples[3].0;
        samples.sort_unstable_by_key(|sample| sample.1);
        writeln!(
            io::stdout().lock(),
            "docker={docker} rows={count} containers={containers:?} images={:?}",
            samples[3].1
        )
        .unwrap();
    }
}

fn fixture(docker: bool, count: usize) -> (String, String) {
    let mut containers = Vec::new();
    let mut images = Vec::new();
    for index in 0..count {
        let labels: Vec<_> = (0..16)
            .map(|label| (format!("audit.label{label}"), "fixture value"))
            .chain([
                ("com.docker.compose.project".into(), "sample"),
                ("com.docker.compose.service".into(), "web"),
            ])
            .collect();
        let labels = if docker {
            serde_json::json!(
                labels
                    .into_iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        } else {
            serde_json::json!(
                labels
                    .into_iter()
                    .collect::<std::collections::BTreeMap<_, _>>()
            )
        };
        let id = format!("{index:012x}");
        let name = format!("sample-web-{index}");
        let (container, image) = if docker {
            (
                serde_json::json!({"ID": id, "Image": "alpine:edge", "Names": name,
                    "State": "running", "Status": "Up 3 seconds", "Labels": labels,
                    "Mounts": "/project", "Networks": "sample_default"}),
                serde_json::json!({"ID": id, "Repository": "alpine", "Tag": "edge",
                    "Size": "7.8MB", "CreatedSince": "2 days ago", "Digest": "<none>"}),
            )
        } else {
            (
                serde_json::json!({"Id": id, "Image": "alpine:edge", "Names": [name],
                    "State": "running", "Labels": labels, "ExitCode": 0,
                    "Mounts": ["/project"], "Networks": ["sample_default"]}),
                serde_json::json!({"Id": id, "RepoTags": ["alpine:edge"], "Size": 7_800_000,
                    "Created": 1770010000, "Names": ["alpine:edge"]}),
            )
        };
        containers.push(container.to_string());
        images.push(image.to_string());
    }
    let payload = |rows: Vec<String>| {
        if docker {
            rows.join("\n")
        } else {
            format!("[{}]", rows.join(","))
        }
    };
    (payload(containers), payload(images))
}
