//! The arena of a view as a tree.

use nocterm_plugin_api::{Node, ValidatedView};

/// A validated view with the children of each node.
pub(crate) struct Tree {
    nodes: Vec<Node>,
    entries: Vec<usize>,
    starts: Vec<usize>,
}

impl Tree {
    pub(crate) fn new(view: ValidatedView) -> Self {
        let nodes = view.into_view().nodes;
        if nodes.is_empty() {
            return Self {
                nodes,
                entries: Vec::new(),
                starts: Vec::new(),
            };
        }
        // The roots occupy bucket zero. Bucket i + 1 holds the children
        // of node i, with one trailing offset to close the last bucket.
        let mut starts = vec![0; nodes.len() + 2];
        for node in &nodes {
            let bucket = node.parent.map_or(0, |parent| usize::from(parent) + 1);
            starts[bucket] += 1;
        }
        let mut end = 0;
        for offset in &mut starts {
            end += *offset;
            *offset = end;
        }
        let mut entries = vec![0; nodes.len()];
        // Each end becomes its bucket's start as entries fill backwards.
        for (index, node) in nodes.iter().enumerate().rev() {
            let bucket = node.parent.map_or(0, |parent| usize::from(parent) + 1);
            starts[bucket] -= 1;
            entries[starts[bucket]] = index;
        }
        Self {
            nodes,
            entries,
            starts,
        }
    }

    pub(crate) fn roots(&self) -> &[usize] {
        &self.entries[..self.starts.get(1).copied().unwrap_or(0)]
    }

    pub(crate) fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub(crate) fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    pub(crate) fn children(&self, index: usize) -> &[usize] {
        &self.entries[self.starts[index + 1]..self.starts[index + 2]]
    }
}
