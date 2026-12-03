use futures::executor::block_on;
use nocterm_agent_storage::FileChatRepository;
use nocterm_ai::{
    history::{self, ChatSummary, ContextId, SavedChat, TranscriptVersion},
    local_environment::LocalEnvironment,
    storage::ChatRepository as _,
};
use nocterm_session::testing::InMemoryFs;
use std::{
    io::Write as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

struct CatalogFixture {
    _root: tempfile::TempDir,
    partitions: [PathBuf; 3],
    fs: Arc<InMemoryFs>,
    repository: FileChatRepository,
}

impl CatalogFixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().canonicalize().unwrap();
        let partitions = [
            path.clone(),
            path.join("scoped-v2/general"),
            path.join("scoped-v3")
                .join(LocalEnvironment::ThisComputer.storage_key())
                .join("general"),
        ];
        let fs = Arc::new(InMemoryFs::default());
        for partition in &partitions {
            seed_parents(&fs, partition);
        }
        let repository = FileChatRepository::new(path, fs.clone());
        Self {
            _root: root,
            partitions,
            fs,
            repository,
        }
    }

    fn seed(&self, version: u32, index: usize, pinned: bool, updated: u64) {
        let mut chat = SavedChat::for_identity("agent".into(), chat_id(index), updated);
        chat.version = version;
        chat.header.name = Some("Catalog test chat".into());
        chat.header.pinned = pinned;
        self.seed_bytes(version, index, history::encode(&chat).unwrap());
    }

    fn seed_bytes(&self, version: u32, index: usize, bytes: Vec<u8>) {
        self.fs
            .seed_native_file(
                &self.partitions[version as usize - 1].join(format!("{}.json", chat_id(index))),
                bytes,
            )
            .unwrap();
    }

    fn seed_current_chats(&self, count: usize) {
        for index in 0..count {
            let (pinned, updated) = rank(index);
            self.seed(
                TranscriptVersion::ENVIRONMENT.wire(),
                index,
                pinned,
                updated,
            );
        }
    }

    fn catalog(&self) -> Vec<ChatSummary> {
        block_on(self.repository.catalog(ContextId::General)).unwrap()
    }
}

fn seed_parents(fs: &InMemoryFs, path: &Path) {
    let parents: Vec<_> = path.ancestors().collect();
    for parent in parents.into_iter().rev() {
        fs.seed_native_directory(parent).unwrap();
    }
}

fn chat_id(index: usize) -> String {
    format!("00000000-0000-4000-8000-{index:012x}")
}

fn rank(index: usize) -> (bool, u64) {
    (index.is_multiple_of(17), (index * 97 % 113) as u64)
}

#[test]
fn catalog_keeps_the_best_rows_and_leaves_equal_ranks_in_discovery_order() {
    let fixture = CatalogFixture::new();
    let limit = history::MAX_RESTORED;
    let count = 3 * limit + 2;
    fixture.seed_current_chats(count);
    let mut expected: Vec<_> = (0..count).collect();
    // InMemoryFs lists child names in lexical order, which matches the numeric
    // fixture IDs. Stable sorting retains the order of those names on rank ties.
    expected.sort_by_key(|index| std::cmp::Reverse(rank(*index)));
    assert_eq!(rank(expected[limit - 1]), rank(expected[limit]));
    let rows = fixture.catalog();
    assert_eq!(rows.len(), limit);
    for (row, index) in rows.iter().zip(expected) {
        assert_eq!(row.id, chat_id(index));
        assert_eq!((row.pinned, row.updated), rank(index));
    }
}

#[test]
fn catalog_retains_preferred_partition_order_and_damaged_records_still_shadow() {
    let fixture = CatalogFixture::new();
    fixture.seed(1, 1, true, 100);
    fixture.seed(2, 2, true, 100);
    fixture.seed(3, 3, true, 100);
    fixture.seed(1, 4, true, 150);
    fixture.seed(2, 4, true, 200);
    fixture.seed_bytes(3, 4, b"invalid transcript".to_vec());
    fixture.seed(2, 5, true, 300);
    fixture.seed(3, 5, false, 0);

    assert_eq!(
        fixture
            .catalog()
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>(),
        [3, 2, 1, 5].map(chat_id)
    );
}

#[test]
#[ignore = "manual release benchmark; compare samples on the same host and profile"]
fn catalog_scan_benchmark() {
    let mut output = std::io::stdout().lock();
    for count in [200, 2_000, 10_000] {
        let fixture = CatalogFixture::new();
        fixture.seed_current_chats(count);
        let expected = fixture.catalog();
        assert_eq!(expected.len(), history::MAX_RESTORED.min(count));
        let mut timings = [0.0; 9];
        for sample in &mut timings {
            let started = Instant::now();
            let catalog = fixture.catalog();
            *sample = started.elapsed().as_secs_f64() * 1_000.0;
            assert_eq!(catalog, expected);
        }
        timings.sort_by(f64::total_cmp);
        writeln!(
            output,
            "{count} transcripts: median {:.3} ms, range {:.3}–{:.3} ms",
            timings[4], timings[0], timings[8]
        )
        .unwrap();
    }
}
