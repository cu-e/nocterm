//! History pagination shared by ordinary restore and Watch recovery.

use nocterm_hub_client::HubClient;
use nocterm_hub_proto::v2;

use super::connector::CallFailure;

pub(super) const HISTORY_PAGE: u32 = 200;
/// The most items a reopened chat shows; older ones stay on the hub.
const MAX_HISTORY: usize = nocterm_ai::history::MAX_SAVED_ENTRIES;

pub(super) fn smaller_page(limit: u32, status: &tonic::Status) -> Option<u32> {
    // Tonic uses OutOfRange when the encoded or decoded response exceeds its byte limit.
    (status.code() == tonic::Code::OutOfRange && limit > 1).then_some(limit / 2)
}

/// Read the newest history window and yield its items in chronological order.
pub(super) async fn restore(
    client: &HubClient,
    chat: &str,
) -> Result<impl Iterator<Item = v2::ChatItem> + use<>, CallFailure> {
    let mut chats = client.chats();
    let mut pages = Vec::new();
    let mut before = 0;
    let mut remaining = MAX_HISTORY;
    let mut limit = HISTORY_PAGE;
    while remaining > 0 {
        let count = (limit as usize).min(remaining) as u32;
        let result = chats
            .history(v2::HistoryRequest {
                chat_id: chat.to_owned(),
                before_seq: before,
                limit: count,
            })
            .await;
        let page = match result {
            Ok(page) => page.into_inner(),
            Err(status) => {
                let Some(smaller) = smaller_page(count, &status) else {
                    return Err(status.into());
                };
                limit = smaller;
                continue;
            }
        };
        if page.items.len() > count as usize {
            return Err(CallFailure::Refused(
                "Invalid Hub history page size.".into(),
            ));
        }
        remaining -= page.items.len();
        let first = page.items.first().map(|item| item.seq);
        pages.push(page.items);
        match first {
            Some(first) if page.more => before = first,
            _ => break,
        }
    }
    Ok(pages.into_iter().rev().flatten())
}
