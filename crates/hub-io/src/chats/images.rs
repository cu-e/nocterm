//! Optional originals for pictures sent on another device or restored from History.
//! Missing, oversized, late and corrupt originals leave a named inline reference.

use std::{collections::HashMap, time::Duration};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nocterm_ai::{
    images::{ImageCollectionBudget, inline_mime, preflight},
    model::content::Image,
};
use nocterm_hub_client::HubClient;
use nocterm_hub_proto::v2;
use sha2::{Digest as _, Sha256};

/// A temporary lookup for one history window or incoming message. An attachment at
/// this position can only use its own verified bytes, even if a name repeats.
#[derive(Default)]
pub(super) struct Pictures {
    by_position: HashMap<(u64, usize), (String, Image)>,
}

impl Pictures {
    pub(super) fn get(&self, seq: u64, index: usize, file: &v2::Attachment) -> Option<&Image> {
        let (digest, image) = self.by_position.get(&(seq, index))?;
        (*digest == file.sha256 && image.mime_type == file.mime).then_some(image)
    }

    /// Download serially, newest messages first. Failed requests consume their
    /// reservations too. The timeout covers the whole batch, not each image.
    pub(super) async fn load<'a>(
        client: &HubClient,
        newest: impl Iterator<Item = &'a v2::ChatItem>,
        budget: &mut ImageCollectionBudget,
        timeout: Duration,
    ) -> Self {
        let mut pictures = Self::default();
        let _ = tokio::time::timeout(timeout, async {
            for item in newest {
                let Some(v2::chat_item::Body::User(message)) = &item.body else {
                    continue;
                };
                for (index, file) in message.attachments.iter().enumerate() {
                    if budget.check_count(1).is_err() || budget.max_source_bytes() == 0 {
                        return;
                    }
                    if !reserve(file, budget) {
                        continue;
                    }
                    if let Some(image) = download(client, file).await {
                        pictures
                            .by_position
                            .insert((item.seq, index), (file.sha256.clone(), image));
                    }
                }
            }
        })
        .await;
        pictures
    }
}

fn reserve(file: &v2::Attachment, budget: &mut ImageCollectionBudget) -> bool {
    let Ok(size) = usize::try_from(file.size) else {
        return false;
    };
    inline_mime(&file.mime)
        && !file.id.is_empty()
        && file.sha256.len() == 64
        && size > 0
        && size <= budget.max_source_bytes()
        && budget.admit(size).is_ok()
}

async fn download(client: &HubClient, file: &v2::Attachment) -> Option<Image> {
    let mut stream = client
        .chats()
        .download(v2::IdRequest {
            id: file.id.clone(),
        })
        .await
        .ok()?
        .into_inner();
    let mut bytes = Vec::with_capacity(file.size as usize);
    while let Some(chunk) = stream.message().await.ok()? {
        if chunk.offset != bytes.len() as u64
            || (chunk.offset == 0 && chunk.size != file.size)
            || chunk.data.is_empty()
            || chunk.data.len() > file.size as usize - bytes.len()
        {
            return None;
        }
        bytes.extend_from_slice(&chunk.data);
    }
    verified(file, &bytes).await
}

/// Keep hashing and Base64 work on the adapter's task so cancellation and the
/// batch deadline release the bytes. A full slice must not end in padding.
async fn verified(file: &v2::Attachment, bytes: &[u8]) -> Option<Image> {
    const SLICE: usize = 3 * 64 * 1024;
    if bytes.len() as u64 != file.size || preflight(bytes).ok()?.format().mime() != file.mime {
        return None;
    }
    let mut digest = Sha256::new();
    for slice in bytes.chunks(SLICE) {
        digest.update(slice);
        tokio::task::yield_now().await;
    }
    if hex::encode(digest.finalize()) != file.sha256 {
        return None;
    }
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for slice in bytes.chunks(SLICE) {
        STANDARD.encode_string(slice, &mut encoded);
        tokio::task::yield_now().await;
    }
    Some(Image::new(encoded, file.mime.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nocterm_ai::images::{MAX_IMAGE_BYTES, MAX_IMAGES};

    #[test]
    fn only_a_bounded_batch_of_eligible_pictures_starts_downloads() {
        let mut budget = ImageCollectionBudget::default();
        let mut file = v2::Attachment {
            id: "image".to_owned(),
            name: "example".to_owned(),
            size: 33,
            mime: "application/pdf".to_owned(),
            sha256: "a".repeat(64),
        };
        assert!(!reserve(&file, &mut budget));
        file.mime = "image/png".to_owned();
        file.size = MAX_IMAGE_BYTES as u64 + 1;
        assert!(!reserve(&file, &mut budget));
        file.size = 33;
        for _ in 0..MAX_IMAGES {
            assert!(reserve(&file, &mut budget));
        }
        assert!(!reserve(&file, &mut budget));
    }

    #[tokio::test]
    async fn a_truncated_substituted_or_mislabeled_download_cannot_supply_a_picture() {
        let bytes = nocterm_ai::testing::images::png_header_fixture(2, 2, 256 * 1024 + 1);
        let mut file = v2::Attachment {
            size: bytes.len() as u64,
            mime: "image/png".to_owned(),
            sha256: hex::encode(Sha256::digest(&bytes)),
            ..Default::default()
        };
        assert_eq!(
            verified(&file, &bytes).await.unwrap().data,
            STANDARD.encode(&bytes)
        );
        assert!(verified(&file, &bytes[..32]).await.is_none());
        file.mime = "image/jpeg".to_owned();
        assert!(verified(&file, &bytes).await.is_none());
        file.mime = "image/png".to_owned();
        file.sha256 = "0".repeat(64);
        assert!(verified(&file, &bytes).await.is_none());
    }
}
