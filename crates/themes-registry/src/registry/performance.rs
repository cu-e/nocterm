use super::*;
use flate2::{Compression, write::GzEncoder};
use nocterm_themes::{Appearance, ThemeDirs, ThemeLibrary};
use std::{
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::TcpListener,
    path::Path,
    sync::Arc,
    time::Instant,
};

fn theme(name: &str, colors: usize) -> Vec<u8> {
    let style = (0..colors)
        .map(|index| (format!("terminal.sample.{index}"), "#102030".into()))
        .collect::<serde_json::Map<_, _>>();
    serde_json::to_vec(&serde_json::json!({
        "themes": [{"name": name, "appearance": "dark", "style": style}]
    }))
    .unwrap()
}

fn archive() -> Vec<u8> {
    let data = theme("Installed Benchmark", 128);
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    let mut archive = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    archive
        .append_data(&mut header, "themes/bench.json", data.as_slice())
        .unwrap();
    archive.into_inner().unwrap().finish().unwrap()
}

fn seed(directory: &Path, count: usize, colors: usize) {
    fs::create_dir(directory).unwrap();
    for index in 0..count {
        let name = format!("Local {index:04}");
        fs::write(
            directory.join(format!("{index:04}.json")),
            theme(&name, colors),
        )
        .unwrap();
    }
}

fn serve_registry(downloads: usize) -> (Arc<ZedRegistry>, std::thread::JoinHandle<()>) {
    let archive = archive();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let registry = Arc::new(ZedRegistry {
        base: reqwest::Url::parse(&format!("http://{address}/")).unwrap(),
        ..ZedRegistry::new().unwrap()
    });
    let server = std::thread::spawn(move || {
        for _ in 0..downloads {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = String::new();
            let mut reader = BufReader::new(&mut stream);
            reader.read_line(&mut request).unwrap();
            assert!(
                request.starts_with("GET /extensions/perf/1/download "),
                "{request}"
            );
            loop {
                request.clear();
                assert_ne!(reader.read_line(&mut request).unwrap(), 0);
                if request == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                archive.len()
            )
            .unwrap();
            stream.write_all(&archive).unwrap();
        }
    });
    (registry, server)
}

#[test]
#[ignore = "release fixture for real theme registry requests, publication and discovery"]
fn measure_install_and_remove_with_large_catalog() {
    const REPEATS: usize = 7;
    let shapes = [(32, 12), (512, 64), (1_800, 128)];
    let (registry, server) = serve_registry(shapes.len() * REPEATS);
    let extension = serde_json::from_str(r#"{"id":"perf","name":"Pack","version":"1"}"#).unwrap();
    for (count, colors) in shapes {
        let directory = tempfile::tempdir().unwrap();
        let dirs = ThemeDirs {
            user: directory.path().join("user"),
            installed: directory.path().join("installed"),
        };
        seed(&dirs.user, count, colors);
        let manifest = dirs.installed.join("perf/extension.toml");
        let library = crate::LocalThemeLibrary::new(dirs, Some(registry.clone()));
        let mut installs = [Duration::ZERO; REPEATS];
        let mut removes = [Duration::ZERO; REPEATS];
        for (install, remove) in installs.iter_mut().zip(&mut removes) {
            let start = Instant::now();
            let receipt = library.install(&extension).unwrap();
            *install = start.elapsed();
            assert_eq!(receipt.catalog.entries().len(), count + 1);
            assert!(
                receipt
                    .catalog
                    .find("Installed Benchmark", Appearance::Dark)
                    .is_some()
            );
            assert!(manifest.is_file());
            let start = Instant::now();
            let receipt = library.uninstall("perf").unwrap();
            *remove = start.elapsed();
            assert_eq!(
                receipt.removed,
                [("Installed Benchmark".to_owned(), Appearance::Dark)]
            );
            assert_eq!(receipt.catalog.entries().len(), count);
            assert!(!manifest.exists());
        }
        installs.sort_unstable();
        removes.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "variants={count} colors={colors} install_median={:?} remove_median={:?}",
            installs[REPEATS / 2],
            removes[REPEATS / 2]
        )
        .unwrap();
    }
    server.join().unwrap();
}
