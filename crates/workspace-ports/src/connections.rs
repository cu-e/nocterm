//! Only user-facing connection metadata crosses this boundary.
use gpui::{ImageSource, SharedString};
use nocterm_session::Target;

#[derive(Clone)]
pub struct ConnectionSummary {
    pub id: SharedString,
    pub name: SharedString,
    pub group: Option<SharedString>,
    pub description: SharedString,
    pub target: Target,
    /// The server's system icon, in its colour; none shows a generic server.
    pub icon: Option<ImageSource>,
    /// The flag of the server's country, once loaded.
    pub flag: Option<ImageSource>,
}

impl std::fmt::Debug for ConnectionSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionSummary")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("group", &self.group)
            .field("description", &self.description)
            .field("target", &self.target)
            .field("has_icon", &self.icon.is_some())
            .field("has_flag", &self.flag.is_some())
            .finish()
    }
}
