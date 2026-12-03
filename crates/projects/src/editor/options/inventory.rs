//! Prepared rows of one captured host's Docker and Podman inventory.
use std::{collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{ListAlignment, ListState, px};
use nocterm_containers::{Container, ContainersError, Engine, Image};
use nocterm_project_providers::EngineInventory;

use super::search::AsciiSearch;

pub(super) type ImageResult = Result<Vec<Image>, ContainersError>;

#[derive(Default)]
pub(super) struct Inventory {
    engines: Vec<EngineRows>,
}

struct EngineRows {
    engine: Engine,
    containers: Result<Vec<Container>, ContainersError>,
    images: Arc<ImageResult>,
    by_image: HashMap<Box<str>, ImageAliases>,
}

struct ImageAliases {
    first: usize,
    rest: Vec<usize>,
}

impl From<EngineInventory> for EngineRows {
    fn from(inventory: EngineInventory) -> Self {
        let mut by_image: HashMap<Box<str>, ImageAliases> = HashMap::new();
        if let Ok(images) = &inventory.images
            && inventory
                .containers
                .as_ref()
                .is_ok_and(|containers| !containers.is_empty())
        {
            for (index, image) in images.iter().enumerate() {
                let key = without_digest_prefix(&image.id);
                if let Some(aliases) = by_image.get_mut(key) {
                    aliases.rest.push(index);
                } else {
                    by_image.insert(
                        key.into(),
                        ImageAliases {
                            first: index,
                            rest: Vec::new(),
                        },
                    );
                }
            }
        }
        Self {
            engine: inventory.engine,
            containers: inventory.containers,
            images: Arc::new(inventory.images),
            by_image,
        }
    }
}

impl EngineRows {
    fn aliases<'a>(&'a self, key: &str) -> impl Iterator<Item = &'a Image> {
        let images = self.images.as_ref().as_deref().unwrap_or_default();
        self.by_image
            .get(without_digest_prefix(key))
            .into_iter()
            .flat_map(|aliases| std::iter::once(aliases.first).chain(aliases.rest.iter().copied()))
            .map(|index| &images[index])
    }

    fn image_label(&self, reference: &str) -> String {
        let digest = without_digest_prefix(reference);
        if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return reference.to_owned();
        }
        self.aliases(reference)
            .find(|image| image.repository.is_some())
            .map_or_else(|| format!("Image sha256:{}", &digest[..12]), Image::name)
    }

    fn matches(&self, container: &Container, search: &mut AsciiSearch) -> bool {
        [container.name.as_str(), &container.id, &container.image]
            .into_iter()
            .any(|text| search.contains(text))
            || self.aliases(&container.image).any(|image| {
                image.id == container.image
                    && search.contains_tagged(
                        image.repository.as_deref().unwrap_or(""),
                        image.tag.as_deref().unwrap_or(""),
                    )
            })
    }
}

fn without_digest_prefix(reference: &str) -> &str {
    reference.strip_prefix("sha256:").unwrap_or(reference)
}

#[derive(Clone, Copy)]
pub(super) enum Row {
    Status(usize),
    Container { engine: usize, index: usize },
}

pub(super) enum RowContent<'a> {
    Status(Engine, Option<&'a ContainersError>),
    Container(Engine, &'a Container, String),
}

impl Inventory {
    pub(super) fn new(inventory: Vec<EngineInventory>) -> Self {
        Self {
            engines: inventory.into_iter().map(EngineRows::from).collect(),
        }
    }

    pub(super) fn images(&self, engine: Engine) -> Option<Arc<ImageResult>> {
        self.engines
            .iter()
            .find(|rows| rows.engine == engine)
            .map(|rows| rows.images.clone())
    }

    pub(super) fn container_name(&self, engine: Engine, id: &str) -> Option<&str> {
        self.engines
            .iter()
            .filter(|rows| rows.engine == engine)
            .filter_map(|rows| rows.containers.as_deref().ok())
            .flatten()
            .find(|container| container.id == id)
            .map(|container| container.name.as_str())
    }

    fn identity(&self, row: Row) -> (Engine, Option<&str>) {
        match row {
            Row::Status(engine) => (self.engines[engine].engine, None),
            Row::Container { engine, index } => {
                let rows = &self.engines[engine];
                let container = &rows.containers.as_deref().unwrap_or_default()[index];
                (rows.engine, Some(&container.id))
            }
        }
    }

    pub(super) fn content(&self, row: Row) -> RowContent<'_> {
        match row {
            Row::Status(engine) => {
                let rows = &self.engines[engine];
                RowContent::Status(rows.engine, rows.containers.as_ref().err())
            }
            Row::Container { engine, index } => {
                let rows = &self.engines[engine];
                let container = &rows.containers.as_deref().unwrap_or_default()[index];
                RowContent::Container(rows.engine, container, rows.image_label(&container.image))
            }
        }
    }

    fn filtered(&self, search: &mut AsciiSearch) -> Vec<Row> {
        let mut filtered = Vec::new();
        for (engine, rows) in self.engines.iter().enumerate() {
            match rows.containers.as_deref() {
                Ok(containers) if !containers.is_empty() => {
                    let engine_matches = search.contains(rows.engine.name());
                    filtered.extend(containers.iter().enumerate().filter_map(
                        |(index, container)| {
                            (engine_matches || rows.matches(container, search))
                                .then_some(Row::Container { engine, index })
                        },
                    ));
                }
                _ => filtered.push(Row::Status(engine)),
            }
        }
        filtered
    }
}

pub(super) struct InventoryList {
    inventory: Arc<Inventory>,
    rows: Rc<Vec<Row>>,
    query: Option<String>,
    has_matches: bool,
    scroll: ListState,
}

impl Default for InventoryList {
    fn default() -> Self {
        Self {
            inventory: Arc::default(),
            rows: Rc::default(),
            query: None,
            has_matches: false,
            scroll: ListState::new(0, ListAlignment::Top, px(96.)),
        }
    }
}

impl InventoryList {
    pub(super) fn replace(&mut self, inventory: Inventory) {
        if let Some(query) = self.query.as_deref() {
            let rows = inventory.filtered(&mut AsciiSearch::new(query));
            let mut position = self.scroll.logical_scroll_top();
            let current = self
                .rows
                .get(position.item_ix)
                .map(|row| self.inventory.identity(*row));
            if let Some(index) = current.and_then(|identity| {
                rows.iter()
                    .position(|row| inventory.identity(*row) == identity)
            }) {
                position.item_ix = index;
            } else {
                position.item_ix = position.item_ix.min(rows.len().saturating_sub(1));
                position.offset_in_item = px(0.);
            }
            self.install_rows(rows);
            self.scroll.scroll_to(position);
        }
        self.inventory = Arc::new(inventory);
    }

    pub(super) fn inventory(&self) -> &Inventory {
        &self.inventory
    }

    pub(super) fn prepare(&mut self, query: &str) -> bool {
        if !self
            .query
            .as_deref()
            .is_some_and(|previous| previous.eq_ignore_ascii_case(query.trim()))
        {
            let mut search = AsciiSearch::new(query);
            let rows = self.inventory.filtered(&mut search);
            self.install_rows(rows);
            self.query = Some(search.into_needle());
        }
        self.has_matches
    }

    fn install_rows(&mut self, rows: Vec<Row>) {
        self.has_matches = rows.iter().any(|row| matches!(row, Row::Container { .. }));
        self.scroll.reset_with_uniform_height(rows.len(), px(80.));
        self.rows = Rc::new(rows);
    }

    pub(super) fn visible_source(&self) -> (Arc<Inventory>, Rc<Vec<Row>>, ListState) {
        (
            self.inventory.clone(),
            self.rows.clone(),
            self.scroll.clone(),
        )
    }
}
