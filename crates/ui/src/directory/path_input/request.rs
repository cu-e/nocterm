//! Resolve a completion against the captured filesystem. With no starting
//! directory, even home discovery waits for the first Tab.
use super::{
    Candidate, CompletionKind, Directory, DirectoryError, DirectoryRead, LocationState, Query,
};
use nocterm_explorer::directory::{PathError, query};
use nocterm_session::local_fs::CancelFlag;
use std::sync::Arc;

pub(super) enum Request {
    Ready(Query),
    DiscoverHome(String),
}

impl Request {
    pub(super) fn prepare(
        value: &str,
        location: &LocationState,
        descend: bool,
    ) -> Result<Self, PathError> {
        let home = location.home();
        let fallback;
        let base = match location.directory() {
            Some(base) => base,
            None => {
                fallback = location.reader().and_then(|reader| reader.absolute(value));
                if let Some(absolute) = &fallback {
                    absolute
                } else if let Some(home) = home {
                    return home_query(value, home).map(Self::Ready);
                } else {
                    return Ok(Self::DiscoverHome(value.to_owned()));
                }
            }
        };
        // A form's unchanged starting directory is a folder, not a sibling prefix.
        let children;
        let draft = if descend
            && location.directory().is_some()
            && base.text() == Some(value)
            && !value.ends_with('/')
        {
            children = format!("{value}/");
            children.as_str()
        } else {
            value
        };
        match query(draft, base, home) {
            Ok(query) => Ok(Self::Ready(query)),
            Err(PathError::HomeUnavailable) => Ok(Self::DiscoverHome(value.to_owned())),
            Err(error) => Err(error),
        }
    }

    pub(super) async fn run(
        self,
        reader: Option<Arc<dyn DirectoryRead>>,
        cancel: CancelFlag,
        kind: CompletionKind,
    ) -> Result<Results, DirectoryError> {
        let reader = reader.ok_or(DirectoryError::Disconnected)?;
        let (query, home) = match self {
            Self::Ready(query) => (query, None),
            Self::DiscoverHome(value) => {
                let home = reader.home().await?;
                cancel.check()?;
                let query = home_query(&value, &home)?;
                (query, Some(home))
            }
        };
        let listing = reader
            .completions(query.directory.clone(), cancel, kind)
            .await?;
        Ok(Results {
            query,
            entries: listing.candidates.into(),
            home,
        })
    }
}

fn home_query(value: &str, home: &Directory) -> Result<Query, PathError> {
    let mut query = query(value, home, Some(home))?;
    if query.head.is_empty() {
        let path = home.text().ok_or(PathError::HomeUnavailable)?;
        query.head = format!("{}/", path.trim_end_matches('/'));
    }
    Ok(query)
}

pub(super) struct Results {
    pub(super) query: Query,
    pub(super) entries: Arc<[Candidate]>,
    pub(super) home: Option<Directory>,
}
