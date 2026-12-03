//! The engines' JSON listings.
//!
//! Docker prints one object per line; Podman prints one array. Their field
//! names differ too (`ID` and a comma-separated `Labels` string against
//! `Id` and a `Labels` object, `Names` as a string against an array), so
//! fields are read loosely rather than into fixed structs.

use serde::{
    Deserializer as _,
    de::{SeqAccess, Visitor},
};
use serde_json::{Map, Value};

use crate::{
    ListingEntity, ListingError,
    model::{Container, Image, State},
};

/// Compose project labels: Docker Compose's, then podman-compose's.
const PROJECT_LABELS: [&str; 2] = ["com.docker.compose.project", "io.podman.compose.project"];
const SERVICE_LABELS: [&str; 2] = ["com.docker.compose.service", "io.podman.compose.service"];

pub(crate) fn containers(output: &str) -> Result<Vec<Container>, ListingError> {
    listing(output, ListingEntity::Container, container)
}

pub(crate) fn images(output: &str) -> Result<Vec<Image>, ListingError> {
    listing(output, ListingEntity::Image, image)
}

fn listing<T>(
    output: &str,
    entity: ListingEntity,
    decode: fn(Map<String, Value>) -> Option<T>,
) -> Result<Vec<T>, ListingError> {
    let mut listing = Listing {
        entity,
        decode,
        rows: Vec::new(),
        index: 0,
        error: None,
    };
    if output.trim_start().starts_with('[') {
        let mut json = serde_json::Deserializer::from_str(output);
        json.deserialize_seq(&mut listing)
            .and_then(|()| json.end())
            .map_err(|source| ListingError::Json {
                line: source.line(),
                source,
            })?;
    } else {
        for (index, line) in output
            .lines()
            .enumerate()
            .filter(|(_, line)| !line.trim().is_empty())
        {
            listing.push(
                serde_json::from_str(line).map_err(|source| ListingError::Json {
                    line: index + source.line(),
                    source,
                })?,
            );
        }
    }
    listing.error.map_or(Ok(listing.rows), Err)
}

struct Listing<T> {
    entity: ListingEntity,
    decode: fn(Map<String, Value>) -> Option<T>,
    rows: Vec<T>,
    index: usize,
    error: Option<ListingError>,
}

impl<T> Listing<T> {
    fn push(&mut self, value: Value) {
        let index = self.index;
        self.index += 1;
        // Validate the entire JSON input. A shape error precedes an ID error
        // even when it occurs later in the listing.
        match value {
            Value::Object(object) if self.error.is_none() => match (self.decode)(object) {
                Some(row) => self.rows.push(row),
                None => {
                    self.error = Some(ListingError::MissingId {
                        entity: self.entity,
                        index,
                    })
                }
            },
            Value::Object(_) => {}
            _ if !matches!(self.error, Some(ListingError::ExpectedObject { .. })) => {
                self.error = Some(ListingError::ExpectedObject { index });
            }
            _ => {}
        }
    }
}

impl<'de, T> Visitor<'de> for &mut Listing<T> {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a sequence")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<(), A::Error> {
        while let Some(row) = sequence.next_element()? {
            self.push(row);
        }
        Ok(())
    }
}

fn container(mut object: Map<String, Value>) -> Option<Container> {
    let id = take_text(&mut object, "ID").or_else(|| take_text(&mut object, "Id"))?;
    let (project, service) = compose_labels(object.get("Labels"));
    let state = State::parse(
        object
            .get("State")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    let status = take_text(&mut object, "Status")
        .filter(|status| !status.is_empty())
        .unwrap_or_else(|| podman_status(&object, &state));
    let mut name = first(object.remove("Names")).unwrap_or_default();
    name.drain(..name.len() - name.trim_start_matches('/').len());
    Some(Container {
        id,
        name,
        image: take_text(&mut object, "Image").unwrap_or_default(),
        state,
        status,
        project,
        service,
    })
}

/// Podman's listing leaves the summary to its templates; this is the part of
/// it the listing carries.
fn podman_status(object: &Map<String, Value>, state: &State) -> String {
    match state {
        State::Running => "Up".into(),
        State::Exited => match object.get("ExitCode").and_then(Value::as_i64) {
            Some(code) => format!("Exited ({code})"),
            None => "Exited".into(),
        },
        State::Other(other) => other.clone(),
        other => format!("{other:?}"),
    }
}

fn image(mut object: Map<String, Value>) -> Option<Image> {
    let id = take_text(&mut object, "ID").or_else(|| take_text(&mut object, "Id"))?;
    let (repository, tag) = match take_text(&mut object, "Repository") {
        Some(repository) => (Some(repository), take_text(&mut object, "Tag")),
        None => match first(object.remove("RepoTags")).or_else(|| first(object.remove("Names"))) {
            Some(name) => match name.rsplit_once(':') {
                Some((repository, tag)) if !tag.contains('/') => {
                    (Some(repository.to_owned()), Some(tag.to_owned()))
                }
                _ => (Some(name), None),
            },
            None => (None, None),
        },
    };
    let untagged = |part: &Option<String>| part.as_deref().is_none_or(|part| part == "<none>");
    let (repository, tag) = if untagged(&repository) {
        (None, None)
    } else if untagged(&tag) {
        (repository, None)
    } else {
        (repository, tag)
    };
    let size = match object.remove("Size") {
        Some(Value::Number(bytes)) => bytes.as_u64().map(human_size).unwrap_or_default(),
        Some(Value::String(size)) => size,
        _ => String::new(),
    };
    Some(Image {
        id,
        repository,
        tag,
        size,
        created: take_text(&mut object, "CreatedSince").unwrap_or_default(),
    })
}

fn take_text(object: &mut Map<String, Value>, key: &str) -> Option<String> {
    into_text(object.remove(key)?)
}

fn into_text(value: Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text),
        _ => None,
    }
}

/// A string, or the first string of an array.
fn first(value: Option<Value>) -> Option<String> {
    match value? {
        Value::String(mut text) => {
            if let Some(comma) = text.find(',') {
                text.truncate(comma);
                text.shrink_to_fit();
            }
            Some(text)
        }
        Value::Array(values) => into_text(values.into_iter().next()?),
        _ => None,
    }
}

fn compose_labels(value: Option<&Value>) -> (Option<String>, Option<String>) {
    match value {
        Some(Value::Object(labels)) => {
            let lookup = |key: &str| labels.get(key).and_then(Value::as_str);
            (
                compose_label(&PROJECT_LABELS, lookup),
                compose_label(&SERVICE_LABELS, lookup),
            )
        }
        Some(Value::String(labels)) => {
            let lookup = |key: &str| {
                labels
                    .split(',')
                    .filter_map(|pair| pair.split_once('='))
                    .find_map(|(name, value)| (name == key).then_some(value))
            };
            (
                compose_label(&PROJECT_LABELS, lookup),
                compose_label(&SERVICE_LABELS, lookup),
            )
        }
        _ => (None, None),
    }
}

fn compose_label<'a>(keys: &[&str], lookup: impl Fn(&str) -> Option<&'a str>) -> Option<String> {
    keys.iter()
        .find_map(|key| lookup(key))
        .filter(|label| !label.is_empty())
        .map(str::to_owned)
}

/// Bytes the way the engines print them: decimal units, three digits.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "kB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1000.0 && unit + 1 < UNITS.len() {
        size /= 1000.0;
        unit += 1;
    }
    let precision = match size {
        _ if unit == 0 => 0,
        size if size >= 100.0 => 0,
        size if size >= 10.0 => 1,
        _ => 2,
    };
    let digits = format!("{size:.precision$}");
    let digits = match digits.contains('.') {
        true => digits.trim_end_matches('0').trim_end_matches('.'),
        false => &digits,
    };
    format!("{digits}{}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_listings_are_one_object_a_line() {
        let output = concat!(
            r#"{"ID":"a1","Image":"postgres:16","Labels":"com.docker.compose.project=shop,com.docker.compose.service=db","Names":"shop-db-1","State":"running","Status":"Up 2 hours"}"#,
            "\n",
            r#"{"ID":"b2","Image":"alpine","Labels":"","Names":"scratch","State":"exited","Status":"Exited (0) 3 days ago"}"#,
            "\n",
        );
        let listed = containers(output).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "a1");
        assert_eq!(listed[0].name, "shop-db-1");
        assert_eq!(listed[0].state, State::Running);
        assert_eq!(listed[0].project.as_deref(), Some("shop"));
        assert_eq!(listed[0].service.as_deref(), Some("db"));
        assert_eq!(listed[1].project, None);
        assert_eq!(listed[1].status, "Exited (0) 3 days ago");
    }

    #[test]
    fn podman_listings_are_one_array() {
        let output = r#"[
            {"Id":"c3","Image":"docker.io/library/nginx:latest","Names":["web"],
             "Labels":{"io.podman.compose.project":"site"},"State":"exited","ExitCode":137},
            {"Id":"d4","Image":"redis","Names":["cache"],"Labels":null,"State":"running"}
        ]"#;
        let listed = containers(output).unwrap();
        assert_eq!(listed[0].name, "web");
        assert_eq!(listed[0].project.as_deref(), Some("site"));
        assert_eq!(listed[0].status, "Exited (137)");
        assert_eq!(listed[1].status, "Up");
        assert_eq!(containers("").unwrap(), []);
        assert_eq!(containers("[]").unwrap(), []);
    }

    #[test]
    fn listings_that_are_not_json_are_an_error() {
        let error = containers("json\njson\n").unwrap_err();
        assert!(matches!(error, ListingError::Json { line: 1, .. }));
        assert!(containers(r#"{"Names":"no-id"}"#).is_err());
    }

    #[test]
    fn malformed_listings_prioritize_json_then_shape_then_missing_ids() {
        let ndjson = "{\"Names\":\"missing id\"}\n\n17\n{\n";
        assert!(matches!(
            crate::decode_containers(ndjson),
            Err(ListingError::Json { line: 4, source }) if source.is_eof()
        ));
        for listing in ["{}\n\n17\nfalse", "[{},17,false]"] {
            assert!(matches!(
                crate::decode_containers(listing),
                Err(ListingError::ExpectedObject { index: 1 })
            ));
        }
        assert!(matches!(
            crate::decode_images("[{\"Id\":\"first\"},{}]"),
            Err(ListingError::MissingId {
                entity: ListingEntity::Image,
                index: 1
            })
        ));
        assert!(matches!(
            crate::decode_images("[{},17] trailing"),
            Err(ListingError::Json { line: 1, .. })
        ));
    }

    #[test]
    fn compose_labels_keep_priority_duplicates_and_fallbacks_from_both_engines() {
        let docker = r#"{"Id":"legacy","Names":"/first,alias","Labels":"io.podman.compose.project=fallback,malformed,com.docker.compose.project=,com.docker.compose.project=late,io.podman.compose.service=worker"}"#;
        let podman = r#"[{"ID":1,"Id":"legacy","Names":["/first","alias"],"Labels":{"com.docker.compose.project":"","io.podman.compose.project":"fallback","com.docker.compose.service":42,"io.podman.compose.service":"worker"}}]"#;
        for input in [docker, podman] {
            let listed = crate::decode_containers(input).unwrap();
            assert_eq!(listed[0].id, "legacy");
            assert_eq!(listed[0].name, "first");
            assert_eq!(listed[0].project, None);
            assert_eq!(listed[0].service.as_deref(), Some("worker"));
        }
    }

    #[test]
    fn images_are_read_from_either_engine() {
        let docker = concat!(
            r#"{"ID":"sha256:1","Repository":"alpine","Tag":"3.20","Size":"7.8MB","CreatedSince":"2 weeks ago"}"#,
            "\n",
            r#"{"ID":"sha256:2","Repository":"<none>","Tag":"<none>","Size":"1GB"}"#,
        );
        let listed = images(docker).unwrap();
        assert_eq!(listed[0].name(), "alpine:3.20");
        assert_eq!(listed[0].created, "2 weeks ago");
        assert_eq!(listed[1].repository, None);
        let podman = r#"[{"Id":"e5","RepoTags":["localhost:5000/app:dev"],"Size":187654321},
                         {"Id":"f6","RepoTags":null,"Size":999}]"#;
        let listed = images(podman).unwrap();
        assert_eq!(listed[0].repository.as_deref(), Some("localhost:5000/app"));
        assert_eq!(listed[0].tag.as_deref(), Some("dev"));
        assert_eq!(listed[0].size, "188MB");
        assert_eq!(listed[1].repository, None);
        assert_eq!(listed[1].size, "999B");
    }

    #[test]
    fn sizes_keep_three_digits() {
        assert_eq!(human_size(7_812_345), "7.81MB");
        assert_eq!(human_size(12_345_678), "12.3MB");
        assert_eq!(human_size(1_000_000_000), "1GB");
    }
}
