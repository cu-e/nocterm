//! ASCII-insensitive literal matching for native inventory controls.
pub(super) struct AsciiSearch {
    needle: String,
    folded: String,
}

impl AsciiSearch {
    pub(super) fn new(input: &str) -> Self {
        Self {
            needle: input.trim().to_ascii_lowercase(),
            folded: String::new(),
        }
    }

    pub(super) fn into_needle(self) -> String {
        self.needle
    }

    pub(super) fn contains(&mut self, text: &str) -> bool {
        if text.contains(&self.needle) {
            return true;
        }
        if text.len() < self.needle.len() || !text.bytes().any(|byte| byte.is_ascii_uppercase()) {
            return false;
        }
        self.folded.clear();
        self.folded.push_str(text);
        self.folded.make_ascii_lowercase();
        self.folded.contains(&self.needle)
    }

    pub(super) fn contains_tagged(&mut self, repository: &str, tag: &str) -> bool {
        self.folded.clear();
        self.folded.push_str(repository);
        self.folded.push(':');
        self.folded.push_str(tag);
        self.folded.make_ascii_lowercase();
        self.folded.contains(&self.needle)
    }
}
