//! File paths carried between independent Explorer and terminal features.
use nocterm_session::{HostAddress, RemoteFs};
use std::{path::PathBuf, sync::Arc};

/// An internal file drag. Remote payloads retain their original connection so
/// switching tabs during a drag cannot redirect a transfer. Rows can share
/// the immutable selection without copying the file paths during paint.
#[derive(Clone)]
pub enum FileDrag {
    Local(Arc<[PathBuf]>),
    Remote(RemoteFileDrag),
}

/// Remote paths and the filesystem on which they exist.
#[derive(Clone)]
pub struct RemoteFileDrag {
    pub sources: Arc<[String]>,
    pub host: HostAddress,
    pub fs: Arc<dyn RemoteFs>,
}
