use agent_client_protocol_schema::v1 as wire;
use nocterm_ai::model::{content::*, diagnostic::ModelError, extensions::Extensions};

pub(super) fn extensions(meta: Option<wire::Meta>) -> Option<Extensions> {
    meta.map(Extensions::from)
}
fn annotations(value: Option<wire::Annotations>) -> Result<Option<Annotations>, ModelError> {
    value
        .map(|value| {
            Ok(Annotations {
                audience: value
                    .audience
                    .map(|values| {
                        values
                            .into_iter()
                            .map(|role| match role {
                                wire::Role::User => Ok(Audience::User),
                                wire::Role::Assistant => Ok(Audience::Assistant),
                                _ => Err(ModelError::Unsupported("content audience")),
                            })
                            .collect::<Result<_, _>>()
                    })
                    .transpose()?,
                last_modified: value.last_modified,
                priority: value.priority,
                meta: extensions(value.meta),
            })
        })
        .transpose()
}
pub(super) fn content(value: wire::ContentBlock) -> Result<Content, ModelError> {
    Ok(match value {
        wire::ContentBlock::Text(value) => Content::Text(Text {
            annotations: annotations(value.annotations)?,
            text: value.text,
            meta: extensions(value.meta),
        }),
        wire::ContentBlock::Image(value) => Content::Image(Image {
            annotations: annotations(value.annotations)?,
            data: value.data.into(),
            mime_type: value.mime_type,
            uri: value.uri,
            meta: extensions(value.meta),
        }),
        wire::ContentBlock::Audio(value) => Content::Audio(Audio {
            annotations: annotations(value.annotations)?,
            data: value.data,
            mime_type: value.mime_type,
            meta: extensions(value.meta),
        }),
        wire::ContentBlock::ResourceLink(value) => Content::ResourceReference(ResourceReference {
            annotations: annotations(value.annotations)?,
            description: value.description,
            mime_type: value.mime_type,
            name: value.name,
            size: value.size,
            title: value.title,
            uri: value.uri,
            meta: extensions(value.meta),
        }),
        wire::ContentBlock::Resource(value) => Content::EmbeddedResource(EmbeddedResource {
            annotations: annotations(value.annotations)?,
            resource: match value.resource {
                wire::EmbeddedResourceResource::TextResourceContents(value) => {
                    ResourceBody::Text(ResourceText {
                        mime_type: value.mime_type,
                        text: value.text,
                        uri: value.uri,
                        meta: extensions(value.meta),
                    })
                }
                wire::EmbeddedResourceResource::BlobResourceContents(value) => {
                    ResourceBody::Blob(ResourceBlob {
                        blob: value.blob,
                        mime_type: value.mime_type,
                        uri: value.uri,
                        meta: extensions(value.meta),
                    })
                }
                _ => return Err(ModelError::Unsupported("embedded resource")),
            },
            meta: extensions(value.meta),
        }),
        _ => return Err(ModelError::Unsupported("content")),
    })
}
