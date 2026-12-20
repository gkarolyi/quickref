use serde::Serialize;
use std::sync::Mutex;
use tauri::{App, Manager, State, Url, ipc::Channel};
use tauri_plugin_deep_link::DeepLinkExt;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum LaunchRequest {
    Search { query: String, scope: String },
    Open { id: String },
}

impl LaunchRequest {
    fn parse(url: &Url) -> Option<Self> {
        if url.scheme() != "quickref"
            || !matches!(url.path(), "" | "/")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.fragment().is_some()
            || url.as_str().len() > 8192
        {
            return None;
        }
        match url.host_str()? {
            "search" => {
                let mut query = None;
                let mut scope = None;
                for (name, value) in url.query_pairs() {
                    match name.as_ref() {
                        "q" if query.is_none() && !value.chars().any(char::is_control) => {
                            query = Some(value.into_owned());
                        }
                        "scope" if scope.is_none() && valid_scope(&value) => {
                            scope = Some(value.to_ascii_lowercase());
                        }
                        _ => return None,
                    }
                }
                Some(Self::Search {
                    query: query.unwrap_or_default(),
                    scope: scope.unwrap_or_default(),
                })
            }
            "open" => {
                let mut params = url.query_pairs();
                let (key, value) = params.next()?;
                (key == "id" && params.next().is_none() && symbol_id(&value).is_some()).then(|| {
                    Self::Open {
                        id: value.into_owned(),
                    }
                })
            }
            _ => None,
        }
    }
}

pub fn symbol_id(value: &str) -> Option<i64> {
    let digits = value.strip_prefix("installed-")?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i64>().ok().filter(|id| *id > 0)
}

fn valid_scope(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
}

#[derive(Default)]
pub struct LaunchInbox(Mutex<Delivery>);

#[derive(Default)]
struct Delivery {
    pending: Option<LaunchRequest>,
    listener: Option<Channel<LaunchRequest>>,
}

#[tauri::command]
pub fn watch_launches(listener: Channel<LaunchRequest>, inbox: State<'_, LaunchInbox>) {
    let mut delivery = inbox.0.lock().unwrap();
    if let Some(request) = delivery.pending.take() {
        let _ = listener.send(request);
    }
    delivery.listener = Some(listener);
}

pub fn install(app: &App) -> tauri::Result<()> {
    app.manage(LaunchInbox::default());
    let handle = app.handle().clone();
    let receive = move |urls: Vec<Url>| {
        let Some(request) = urls.iter().rev().find_map(LaunchRequest::parse) else {
            return;
        };
        let inbox = handle.state::<LaunchInbox>();
        let mut delivery = inbox.0.lock().unwrap();
        if !delivery
            .listener
            .as_ref()
            .is_some_and(|listener| listener.send(request.clone()).is_ok())
        {
            delivery.pending = Some(request);
        }
        drop(delivery);
        if let Some(window) = handle.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    };
    if let Some(urls) = app
        .deep_link()
        .get_current()
        .map_err(std::io::Error::other)?
    {
        receive(urls);
    }
    app.deep_link()
        .on_open_url(move |event| receive(event.urls()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_scoped_quicklink() {
        let url =
            Url::parse("quickref://search?scope=Go&q=Map%3A%3Anew%20%2B%20%26%C3%A9").unwrap();
        assert_eq!(
            LaunchRequest::parse(&url),
            Some(LaunchRequest::Search {
                query: "Map::new + &é".into(),
                scope: "go".into(),
            })
        );
    }

    #[test]
    fn accepts_an_exact_installed_result() {
        let url = Url::parse("quickref://open?id=installed-42").unwrap();
        assert_eq!(
            LaunchRequest::parse(&url),
            Some(LaunchRequest::Open {
                id: "installed-42".into()
            })
        );
    }

    #[test]
    fn accepts_only_supported_actions_and_parameters() {
        for link in [
            "https://search?q=x",
            "quickref://import?q=x",
            "quickref://search/x?q=x",
            "quickref://user@search?q=x",
            "quickref://search:123?q=x",
            "quickref://search?q=x#y",
            "quickref://search?q=x&q=y",
            "quickref://search?scope=a%2Fb",
            "quickref://search?q=a%00b",
            "quickref://open?id=installed-0",
            "quickref://open?id=%2Ftmp%2Ffile",
            "quickref://open?id=installed-1&q=other",
        ] {
            assert_eq!(
                LaunchRequest::parse(&Url::parse(link).unwrap()),
                None,
                "{link}"
            );
        }
    }
}
