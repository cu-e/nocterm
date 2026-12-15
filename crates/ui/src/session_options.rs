//! Shared standard controls for global defaults and per-profile inheritance.
use crate::directory::{DirectoryRead, PathInput};
use gpui_kit::{
    App, Context, Entity, Focusable as _, Subscription, Window,
    component::{
        ActiveTheme as _, IndexPath,
        input::{Input, InputEvent, InputState},
        select::{SearchableVec, Select, SelectEvent, SelectState},
        v_flex,
    },
    div,
    prelude::*,
};
use nocterm_session::{
    Charset, LoggingOptions, ProxyConfig, SessionOptions, SessionOptionsError, TERM_PRESETS,
};
use std::sync::Arc;
/// An input that cannot be turned into validated session overrides.
#[derive(Debug, thiserror::Error)]
pub enum SessionOptionsInputError {
    #[error("Proxy port must be from 1 to 65535.")]
    ProxyPort(#[source] std::num::ParseIntError),
    #[error("Log size must be from 1 to 1024 MiB.")]
    LogSize(#[source] std::num::ParseIntError),
    #[error(transparent)]
    Validation(#[from] SessionOptionsError),
}

fn proxy_port(value: &str) -> Result<u16, SessionOptionsInputError> {
    value
        .trim()
        .parse()
        .map_err(SessionOptionsInputError::ProxyPort)
}

fn log_size(value: &str) -> Result<u32, SessionOptionsInputError> {
    value
        .trim()
        .parse()
        .map_err(SessionOptionsInputError::LogSize)
}

/// The proxy choice that routes the first connection through a Nocterm hub.
const HUB: &str = "Nocterm hub";

type Choice = Entity<SelectState<SearchableVec<&'static str>>>;
struct LogCompletion {
    reader: Arc<dyn DirectoryRead>,
    path: Entity<PathInput>,
}

pub struct SessionOptionsEditor {
    inherit: bool,
    term: Choice,
    charset: Choice,
    proxy: Choice,
    logging: Choice,
    custom: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    hub: Entity<InputState>,
    directory: Entity<InputState>,
    log_completion: Option<LogCompletion>,
    limit: Entity<InputState>,
    remote_dns: bool,
    _subscriptions: Vec<Subscription>,
}
impl SessionOptionsEditor {
    #[expect(clippy::too_many_lines, reason = "predates the limit")]
    pub fn new(
        options: SessionOptions,
        inherit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choice = |mut values: Vec<&'static str>,
                      selected: &str,
                      window: &mut Window,
                      cx: &mut Context<Self>| {
            if inherit {
                values.insert(0, "Inherit");
            }
            let index = values
                .iter()
                .position(|value| *value == selected)
                .unwrap_or(0);
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(values),
                    Some(IndexPath::new(index)),
                    window,
                    cx,
                )
            })
        };
        let mut terms = TERM_PRESETS.to_vec();
        terms.push("Custom");
        let term = choice(
            terms,
            match options.term.as_deref() {
                None if inherit => "Inherit",
                None => TERM_PRESETS[0],
                Some(value) if TERM_PRESETS.contains(&value) => value,
                Some(_) => "Custom",
            },
            window,
            cx,
        );
        let charset = choice(
            Charset::ALL.iter().map(|c| c.label()).collect(),
            options.charset.map(Charset::label).unwrap_or(if inherit {
                "Inherit"
            } else {
                "UTF-8"
            }),
            window,
            cx,
        );
        let proxy = choice(
            vec!["Direct", "HTTP CONNECT", "SOCKS5", HUB],
            match options.proxy {
                None if inherit => "Inherit",
                Some(ProxyConfig::HttpConnect { .. }) => "HTTP CONNECT",
                Some(ProxyConfig::Socks5 { .. }) => "SOCKS5",
                Some(ProxyConfig::Hub { .. }) => HUB,
                _ => "Direct",
            },
            window,
            cx,
        );
        let logging = choice(
            vec!["Manual only", "Automatic"],
            match options.logging.as_ref() {
                None if inherit => "Inherit",
                Some(log) if log.auto_start => "Automatic",
                _ => "Manual only",
            },
            window,
            cx,
        );
        let hub_address = match &options.proxy {
            Some(ProxyConfig::Hub { address }) => address.clone(),
            _ => String::new(),
        };
        let (proxy_host, proxy_port, remote_dns) = match options.proxy {
            Some(ProxyConfig::HttpConnect { host, port }) => (host, port, true),
            Some(ProxyConfig::Socks5 {
                host,
                port,
                remote_dns,
            }) => (host, port, remote_dns),
            _ => (String::new(), 1080, true),
        };
        let log = options.logging.unwrap_or_default();
        let field = |text: String, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(text))
        };
        let custom = field(options.term.unwrap_or_default(), window, cx);
        let host = field(proxy_host, window, cx);
        let port = field(proxy_port.to_string(), window, cx);
        let hub = field(hub_address, window, cx);
        let directory = field(
            log.directory
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            window,
            cx,
        );
        let limit = field(log.max_file_mib.to_string(), window, cx);
        let mut subscriptions = Vec::new();
        for select in [&term, &charset, &proxy, &logging] {
            subscriptions.push(cx.subscribe(
                select,
                |_, _, _: &SelectEvent<SearchableVec<&'static str>>, cx| cx.notify(),
            ));
        }
        for input in [&custom, &host, &port, &hub, &directory, &limit] {
            subscriptions.push(cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify()));
        }
        Self {
            inherit,
            term,
            charset,
            proxy,
            logging,
            custom,
            host,
            port,
            hub,
            directory,
            log_completion: None,
            limit,
            remote_dns,
            _subscriptions: subscriptions,
        }
    }

    /// Session logs are written on this computer, including for SSH profiles.
    pub fn with_local_directories(
        mut self,
        reader: Option<Arc<dyn DirectoryRead>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        self.log_completion = reader.map(|reader| LogCompletion {
            path: cx.new(|cx| {
                PathInput::field(self.directory.clone(), None, reader.clone(), window, cx)
                    .configure_input(|input, _| input.id("session-log-directory"))
            }),
            reader,
        });
        self
    }

    fn selected(choice: &Choice, cx: &App) -> &'static str {
        choice
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or("Inherit")
    }
    pub fn options(&self, cx: &App) -> Result<SessionOptions, SessionOptionsInputError> {
        let term = match Self::selected(&self.term, cx) {
            "Inherit" => None,
            "Custom" => Some(self.custom.read(cx).value().trim().to_owned()),
            value => Some(value.to_owned()),
        };
        let charset = Charset::ALL
            .into_iter()
            .find(|c| c.label() == Self::selected(&self.charset, cx));
        let proxy = match Self::selected(&self.proxy, cx) {
            "Inherit" => None,
            "Direct" => Some(ProxyConfig::Direct),
            HUB => Some(ProxyConfig::Hub {
                address: self.hub.read(cx).value().trim().to_owned(),
            }),
            kind => {
                let host = self.host.read(cx).value().trim().to_owned();
                let port = proxy_port(self.port.read(cx).value().as_ref())?;
                Some(if kind == "HTTP CONNECT" {
                    ProxyConfig::HttpConnect { host, port }
                } else {
                    ProxyConfig::Socks5 {
                        host,
                        port,
                        remote_dns: self.remote_dns,
                    }
                })
            }
        };
        let logging = match Self::selected(&self.logging, cx) {
            "Inherit" => None,
            kind => Some(LoggingOptions {
                auto_start: kind == "Automatic",
                directory: Some(self.directory.read(cx).value().trim().to_owned())
                    .filter(|text| !text.is_empty())
                    .map(Into::into),
                max_file_mib: log_size(self.limit.read(cx).value().as_ref())?,
            }),
        };
        let options = SessionOptions {
            term,
            charset,
            proxy,
            logging,
        };
        options.validate()?;
        Ok(options)
    }
    pub fn reset(&mut self, options: SessionOptions, window: &mut Window, cx: &mut Context<Self>) {
        let was_focused = [&self.term, &self.charset, &self.proxy, &self.logging]
            .iter()
            .any(|choice| {
                choice
                    .read(cx)
                    .focus_handle(cx)
                    .contains_focused(window, cx)
            })
            || [
                &self.custom,
                &self.host,
                &self.port,
                &self.hub,
                &self.directory,
                &self.limit,
            ]
            .iter()
            .any(|input| input.read(cx).focus_handle(cx).contains_focused(window, cx));
        let reader = self.log_completion.as_ref().map(|log| log.reader.clone());
        *self =
            Self::new(options, self.inherit, window, cx).with_local_directories(reader, window, cx);
        if was_focused {
            window.focus(&self.term.read(cx).focus_handle(cx), cx);
        }
        cx.notify();
    }
    fn field(label: &'static str, input: &Entity<InputState>) -> impl IntoElement {
        v_flex()
            .gap_1()
            .child(div().text_sm().child(label))
            .child(Input::new(input))
    }

    fn log_directory(&self) -> impl IntoElement {
        v_flex()
            .gap_1()
            .child(div().text_sm().child("Log directory (empty: default)"))
            .child(match &self.log_completion {
                Some(log) => log.path.clone().into_any_element(),
                None => Input::new(&self.directory)
                    .id("session-log-directory")
                    .into_any_element(),
            })
    }
}

impl gpui_kit::Focusable for SessionOptionsEditor {
    fn focus_handle(&self, cx: &App) -> gpui_kit::FocusHandle {
        self.term.read(cx).focus_handle(cx)
    }
}
impl Render for SessionOptionsEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let proxy = Self::selected(&self.proxy, cx);
        let logging = Self::selected(&self.logging, cx);
        v_flex().gap_3().w_full()
            .when(self.inherit,|form|form.child(div().text_xs().text_color(cx.theme().muted_foreground).child("Inherit uses the current global setting on the next connection.")))
            .child(div().text_sm().child("Terminal type (TERM)"))
            .child(Select::new(&self.term).id("session-term").w_full())
            .when(Self::selected(&self.term,cx)=="Custom",|form|form.child(Self::field("Custom TERM",&self.custom)))
            .child(div().text_sm().child("Text charset"))
            .child(Select::new(&self.charset).id("session-charset").w_full())
            .child(div().text_sm().child("Proxy"))
            .child(Select::new(&self.proxy).id("session-proxy").w_full())
            .when(matches!(proxy,"HTTP CONNECT"|"SOCKS5"),|form|form.child(Self::field("Proxy host",&self.host)).child(Self::field("Proxy port",&self.port))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child("Proxy authentication is not supported yet."))
                .when(proxy=="SOCKS5",|form|form.child(gpui_kit::component::button::Button::new("proxy-dns").label(if self.remote_dns {"DNS through proxy"}else{"DNS on this computer"}).on_click(cx.listener(|this,_,_,cx|{this.remote_dns = !this.remote_dns;cx.notify();})))))
            .when(proxy==HUB,|form|form.child(Self::field("Hub address",&self.hub))
                .child(div().text_xs().text_color(cx.theme().muted_foreground).child("The hub relays the first connection and sees the address, not the traffic. Host keys and sign-in stay on this computer; sign in to the hub first.")))
            .child(div().text_sm().child("Session output logging"))
            .child(Select::new(&self.logging).id("session-logging").w_full())
            .when(logging!="Inherit",|form|form.child(self.log_directory()).child(Self::field("Maximum log size (MiB)",&self.limit)).child(div().text_xs().text_color(cx.theme().muted_foreground).child("Logs contain received terminal output, including escape sequences and any sensitive text the remote program prints. Authentication prompts and sent input are excluded.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, WindowOptions, test::TestWindowExt as _};
    #[test]
    fn numeric_input_errors_preserve_parse_causes_and_field_identity() {
        let proxy = proxy_port("65536").unwrap_err();
        assert!(matches!(proxy, SessionOptionsInputError::ProxyPort(_)));
        let source = std::error::Error::source(&proxy)
            .unwrap()
            .downcast_ref::<std::num::ParseIntError>()
            .unwrap();
        assert_eq!(source.kind(), &std::num::IntErrorKind::PosOverflow);
        let log = log_size("private-invalid-number").unwrap_err();
        assert!(matches!(log, SessionOptionsInputError::LogSize(_)));
        assert!(
            std::error::Error::source(&log)
                .unwrap()
                .is::<std::num::ParseIntError>()
        );
        assert!(!format!("{log:?}").contains("private-invalid-number"));
        assert_eq!(proxy.to_string(), "Proxy port must be from 1 to 65535.");
        assert_eq!(log.to_string(), "Log size must be from 1 to 1024 MiB.");
        assert_eq!(proxy_port(" 65535 ").unwrap(), 65535);
        assert_eq!(log_size(" 1024 ").unwrap(), 1024);
        assert_eq!(
            proxy_port("0").unwrap(),
            0,
            "domain validation owns the range"
        );
        assert!(log_size("").is_err());
    }

    #[gpui_kit::test]
    fn options_keeps_domain_range_errors_after_numeric_input(cx: &mut TestAppContext) {
        let (handle, editor) = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                (nocterm_store::SettingsConfig::in_memory(Default::default())).install(cx),
                cx,
            );
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    SessionOptionsEditor::new(
                        SessionOptions {
                            proxy: Some(ProxyConfig::HttpConnect {
                                host: "proxy.example".into(),
                                port: 0,
                            }),
                            ..Default::default()
                        },
                        true,
                        window,
                        cx,
                    )
                })
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            assert!(matches!(
                editor.read(cx).options(cx),
                Err(SessionOptionsInputError::Validation(
                    SessionOptionsError::Proxy(nocterm_session::ProxyError::ZeroPort)
                ))
            ));
            editor.update(cx, |editor, cx| {
                editor.reset(
                    SessionOptions {
                        logging: Some(LoggingOptions {
                            max_file_mib: 1025,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            assert!(matches!(
                editor.read(cx).options(cx),
                Err(SessionOptionsInputError::Validation(
                    SessionOptionsError::Logging(nocterm_session::LoggingError::InvalidSize {
                        value: 1025
                    })
                ))
            ));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn native_term_choice_and_custom_validation_preserve_inheritance(cx: &mut TestAppContext) {
        let (handle, editor) = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                (nocterm_store::SettingsConfig::in_memory(Default::default())).install(cx),
                cx,
            );
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| SessionOptionsEditor::new(Default::default(), true, window, cx))
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                editor.read(cx).options(cx).unwrap(),
                SessionOptions::default()
            );
            window.within("session-term").click("input", cx);
            window.press("down", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            assert_eq!(
                editor.read(cx).options(cx).unwrap().term.as_deref(),
                Some("xterm-256color")
            );
            editor.update(cx, |editor, cx| {
                editor.term.update(cx, |select, cx| {
                    select.set_selected_value(&"Custom", window, cx)
                });
                editor
                    .custom
                    .update(cx, |input, cx| input.set_value("invalid TERM", window, cx));
                assert!(editor.options(cx).is_err());
                editor
                    .custom
                    .update(cx, |input, cx| input.set_value("ansi", window, cx));
                assert_eq!(editor.options(cx).unwrap().term.as_deref(), Some("ansi"));
                editor.charset.update(cx, |select, cx| {
                    select.set_selected_value(&"Windows-1251", window, cx)
                });
                assert_eq!(
                    editor.options(cx).unwrap().charset,
                    Some(Charset::Windows1251)
                );
                editor.reset(Default::default(), window, cx);
                assert_eq!(editor.options(cx).unwrap(), SessionOptions::default());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn a_hub_route_keeps_its_address_and_needs_one(cx: &mut TestAppContext) {
        let (handle, editor) = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                (nocterm_store::SettingsConfig::in_memory(Default::default())).install(cx),
                cx,
            );
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| SessionOptionsEditor::new(Default::default(), false, window, cx))
            })
            .unwrap()
        });
        let hub = |address: &str| SessionOptions {
            proxy: Some(ProxyConfig::Hub {
                address: address.into(),
            }),
            ..Default::default()
        };
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            for options in [hub("hub.example.com:7443"), hub("hub.example.com")] {
                editor.update(cx, |editor, cx| editor.reset(options.clone(), window, cx));
                // Without inherit the other fields read back as their defaults.
                assert_eq!(editor.read(cx).options(cx).unwrap().proxy, options.proxy);
            }
            editor.update(cx, |editor, cx| {
                editor.reset(Default::default(), window, cx)
            });
            window.within("session-proxy").click("input", cx);
            for _ in 0..3 {
                window.press("down", cx);
            }
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, _, cx| {
            assert!(matches!(
                editor.read(cx).options(cx),
                Err(SessionOptionsInputError::Validation(
                    SessionOptionsError::Proxy(nocterm_session::ProxyError::EmptyHubAddress)
                ))
            ));
        })
        .unwrap();
    }

    #[cfg(unix)]
    #[gpui_kit::test]
    fn log_directory_completion_stays_local_after_reset(cx: &mut TestAppContext) {
        use nocterm_explorer::testing::MemoryDirectoryReader;
        use nocterm_session::testing::InMemoryFs;
        use std::path::Path;

        let fs = Arc::new(InMemoryFs::default());
        fs.seed_native_directory(Path::new("/logs")).unwrap();
        fs.seed_native_directory(Path::new("/logs/work")).unwrap();
        fs.seed_native_file(Path::new("/logs/ignored"), vec![])
            .unwrap();
        let (handle, editor) = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::directory::install_bindings(cx);
            crate::init(
                crate::DesignTokens::builtin(),
                nocterm_store::SettingsConfig::in_memory(Default::default()).install(cx),
                cx,
            );
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| {
                    SessionOptionsEditor::new(Default::default(), true, window, cx)
                        .with_local_directories(
                            Some(Arc::new(MemoryDirectoryReader::local(fs))),
                            window,
                            cx,
                        )
                })
            })
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            let options = SessionOptions {
                logging: Some(LoggingOptions {
                    directory: Some("/logs/".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            editor.update(cx, |editor, cx| editor.reset(options, window, cx));
            window.render_frame(cx);
            window.click("session-log-directory", cx);
            window.press("tab", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find(("path-suggestion", 0usize)).label(),
                Some("work")
            );
            assert!(window.try_find(("path-suggestion", 1usize)).is_none());
            window.press("enter", cx);
            let log = editor.read(cx).options(cx).unwrap().logging.unwrap();
            assert_eq!(log.directory.as_deref(), Some(Path::new("/logs/work")));
        })
        .unwrap();
    }
}
