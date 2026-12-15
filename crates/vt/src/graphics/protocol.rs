//! Direct transfers only. Never interpret a payload as a path or shared memory name.
use super::{
    Format, MAX_SOURCE_BYTES, Source,
    layout::{Extent, Layout},
};
use crate::osc_guard::Kind;

#[derive(Default, Clone, Copy)]
pub(super) struct Identity {
    pub image: u32,
    pub placement: u32,
}
#[derive(Default)]
pub(super) struct Request {
    pub id: Identity,
    pub quiet: u8,
}

impl Request {
    pub(super) fn reply(&self, status: &str) -> Option<String> {
        if self.id.image == 0 || self.quiet >= 2 || (self.quiet == 1 && status == "OK") {
            return None;
        }
        let mut answer = format!("\x1b_Gi={}", self.id.image);
        if self.id.placement != 0 {
            answer.push_str(&format!(",p={}", self.id.placement));
        }
        Some(format!("{answer};{status}\x1b\\"))
    }
}
pub(super) enum Action {
    Send(Source, Option<Layout>),
    Put(Layout),
    Delete { all: bool, free: bool },
    Query,
    Unsupported,
}

pub(super) struct Transfer {
    kind: Kind,
    request: Request,
    layout: Option<Layout>,
    source: Source,
}
type Command = (Request, Action);
impl Transfer {
    pub(super) fn receive(
        current: &mut Option<Self>,
        kind: Kind,
        header: &[u8],
        data: Vec<u8>,
    ) -> Option<Command> {
        let prior = current.take().filter(|p| p.kind == kind);
        match kind {
            Kind::Kitty => Self::kitty(current, prior, data),
            Kind::Iterm => Self::iterm(current, prior, std::str::from_utf8(header).ok()?, data),
            Kind::Sixel => {
                let transparent = header.split(|b| *b == b';').nth(1) == Some(b"1");
                let source = Source {
                    format: Format::Sixel { transparent },
                    zlib: false,
                    bytes: data,
                };
                Some((
                    Request::default(),
                    Action::Send(source, Some(Layout::default())),
                ))
            }
        }
    }

    fn iterm(
        current: &mut Option<Self>,
        prior: Option<Self>,
        header: &str,
        data: Vec<u8>,
    ) -> Option<Command> {
        if header == "FileEnd" {
            return prior?.finish();
        }
        if header == "FilePart=" {
            return prior?.append(current, &data, true);
        }
        let (key, options) = header.split_once('=')?;
        let mut layout = Layout::default();
        let mut inline = false;
        for pair in options.split(';') {
            let Some((name, value)) = pair.split_once('=') else {
                continue;
            };
            match name {
                "inline" => inline = value == "1",
                "width" => layout.width = Extent::parse(value)?,
                "height" => layout.height = Extent::parse(value)?,
                "preserveAspectRatio" => layout.stretch = value == "0",
                _ => {}
            }
        }
        if !inline {
            return None;
        }
        let transfer = Self {
            kind: Kind::Iterm,
            request: Request::default(),
            layout: Some(layout),
            source: Source {
                format: Format::File,
                zlib: false,
                bytes: data,
            },
        };
        if key == "MultipartFile" {
            *current = Some(transfer);
            None
        } else {
            transfer.finish()
        }
    }

    fn kitty(current: &mut Option<Self>, prior: Option<Self>, data: Vec<u8>) -> Option<Command> {
        let end = memchr::memchr(b';', &data).unwrap_or(data.len());
        if end > 4096 {
            return None;
        }
        let mut keys = [None; 128];
        for pair in std::str::from_utf8(&data[..end])
            .ok()?
            .split(',')
            .filter(|s| !s.is_empty())
        {
            let (key, value) = pair.split_once('=')?;
            let [letter] = key.as_bytes() else {
                return None;
            };
            *keys.get_mut(usize::from(*letter))? = Some(value);
        }
        let get = |key: u8| keys[usize::from(key)];
        let more = get(b'm') == Some("1");
        let bytes = data.get(end + 1..).unwrap_or_default();
        if let Some(transfer) =
            prior.filter(|_| get(b'a').is_none() && get(b'i').is_none() && get(b'f').is_none())
        {
            return transfer.append(current, bytes, more);
        }
        let number = |key| get(key).unwrap_or("0").parse().ok();
        let id = Identity {
            image: number(b'i')?,
            placement: number(b'p')?,
        };
        let request = Request {
            id,
            quiet: get(b'q').unwrap_or("0").parse().ok()?,
        };
        let action = get(b'a').unwrap_or("t");
        let layout = Layout {
            width: Extent::Cells(get(b'c').unwrap_or("0").parse().ok()?),
            height: Extent::Cells(get(b'r').unwrap_or("0").parse().ok()?),
            stationary: get(b'C') == Some("1"),
            stretch: get(b'c').is_some() && get(b'r').is_some(),
        };
        let command = match action {
            "d" => match get(b'd').unwrap_or("a") {
                key @ ("a" | "A" | "i" | "I") => Action::Delete {
                    all: matches!(key, "a" | "A"),
                    free: matches!(key, "A" | "I"),
                },
                _ => Action::Unsupported,
            },
            "p" if id.image != 0 => Action::Put(layout),
            _ if get(b't').is_some_and(|t| t != "d") => Action::Unsupported,
            "q" => Action::Query,
            "T" | "t" => {
                let format = match get(b'f').unwrap_or("32") {
                    "100" => Format::File,
                    f @ ("24" | "32") => Format::Rgb {
                        width: number(b's')?,
                        height: number(b'v')?,
                        alpha: f == "32",
                    },
                    _ => return Some((request, Action::Unsupported)),
                };
                let source = Source {
                    format,
                    zlib: get(b'o') == Some("z"),
                    bytes: Vec::new(),
                };
                let layout = (action == "T").then_some(layout);
                return Self {
                    kind: Kind::Kitty,
                    request,
                    layout,
                    source,
                }
                .append(current, bytes, more);
            }
            _ => Action::Unsupported,
        };
        Some((request, command))
    }
    fn append(mut self, current: &mut Option<Self>, bytes: &[u8], more: bool) -> Option<Command> {
        if bytes.len() > MAX_SOURCE_BYTES - self.source.bytes.len() {
            return None;
        }
        super::append(&mut self.source.bytes, bytes);
        if more {
            *current = Some(self);
            None
        } else {
            self.finish()
        }
    }
    fn finish(self) -> Option<Command> {
        (!self.source.bytes.is_empty())
            .then_some((self.request, Action::Send(self.source, self.layout)))
    }
}
