//! One browser session driven only by the narrow helper protocol.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use crate::browser::{BrowserError, BrowserProcess};
use crate::cdp::{Cdp, CdpError};

const CDP_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_COOKIES: usize = 512;
const MAX_COOKIE_INPUT: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandError {
    InvalidRequest,
    UnsupportedCommand,
    UnsupportedChannel,
    BrowserUnavailable,
    InvalidProfile,
    LaunchFailed,
    LaunchTimeout,
    AlreadyLaunched,
    NotLaunched,
    BrowserClosed,
    NavigationFailed,
    NavigationTimeout,
    InvalidUrl,
    InvalidCookies,
    PageUnavailable,
    Timeout,
    Internal,
}

impl CommandError {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::UnsupportedCommand => "unsupported_command",
            Self::UnsupportedChannel => "unsupported_channel",
            Self::BrowserUnavailable => "browser_unavailable",
            Self::InvalidProfile => "invalid_profile",
            Self::LaunchFailed => "launch_failed",
            Self::LaunchTimeout => "launch_timeout",
            Self::AlreadyLaunched => "already_launched",
            Self::NotLaunched => "not_launched",
            Self::BrowserClosed => "browser_closed",
            Self::NavigationFailed => "navigation_failed",
            Self::NavigationTimeout => "navigation_timeout",
            Self::InvalidUrl => "invalid_url",
            Self::InvalidCookies => "invalid_cookies",
            Self::PageUnavailable => "page_unavailable",
            Self::Timeout => "timeout",
            Self::Internal => "internal_error",
        }
    }
}

impl From<BrowserError> for CommandError {
    fn from(error: BrowserError) -> Self {
        match error {
            BrowserError::UnsupportedChannel => Self::UnsupportedChannel,
            BrowserError::Unavailable => Self::BrowserUnavailable,
            BrowserError::InvalidProfile => Self::InvalidProfile,
            BrowserError::LaunchFailed => Self::LaunchFailed,
            BrowserError::LaunchTimeout => Self::LaunchTimeout,
        }
    }
}

struct PageTarget {
    target_id: String,
    session_id: String,
    frame_id: String,
    loader_id: String,
    committed: bool,
    dom_loaded: bool,
    loaded: bool,
    url: String,
    title: String,
}

// For manual sign-in the browser owns navigation. Only attach to a page
// when it has returned to the requested HTTPS origin, never to the form,
// a recovery tab or a cross-origin frame.
struct InteractiveWindow {
    origin: String,
    startup_deadline: Instant,
    seen_page: bool,
    returned_target: Option<String>,
}

impl InteractiveWindow {
    fn new(origin: &str, timeout: Duration) -> Result<Self, CommandError> {
        // This is a process argument. Reject paths, credentials, query strings,
        // fragments and switches, even if a caller passes a full redirect URL.
        let host = origin
            .strip_prefix("https://")
            .and_then(|s| s.strip_suffix('/'))
            .ok_or(CommandError::InvalidUrl)?;
        if host.len() > 253 || host.split('.').any(|label| {
            label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-')
                || !label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        }) {
            return Err(CommandError::InvalidUrl);
        }
        Ok(Self {
            origin: origin.to_owned(),
            startup_deadline: Instant::now() + timeout,
            seen_page: false,
            returned_target: None,
        })
    }

    fn observe(&mut self, targets: &Value) -> Result<Value, CommandError> {
        let infos = targets["targetInfos"].as_array().ok_or(CommandError::Internal)?;
        self.returned_target = None;
        let mut open = false;
        for info in infos {
            if info["type"] != "page" || info["subtype"].is_string() {
                continue;
            }
            open = true;
            if info["url"].as_str().is_some_and(|url| url.starts_with(&self.origin)) {
                if let Some(id) = info["targetId"].as_str().filter(|id| !id.is_empty()) {
                    self.returned_target = Some(id.to_owned());
                    break;
                }
            }
        }
        if !open && self.seen_page {
            return Ok(closed_state());
        }
        if !open && Instant::now() >= self.startup_deadline {
            return Err(CommandError::LaunchTimeout);
        }
        self.seen_page |= open;
        // Never send redirect URLs or titles across the helper protocol.
        let url = if self.returned_target.is_some() { self.origin.as_str() } else { "" };
        Ok(json!({"open": true, "url": url, "title": ""}))
    }
}

pub struct Session {
    interactive: Option<InteractiveWindow>,
    browser: Option<BrowserProcess>,
    cdp: Option<Cdp>,
    pages: Vec<PageTarget>,
    active: usize,
    closed: bool,
}

impl Session {
    pub fn new() -> Self {
        Self {
            interactive: None,
            browser: None,
            cdp: None,
            pages: Vec::new(),
            active: 0,
            closed: false,
        }
    }

    pub fn handle(&mut self, command: &str, params: &Value) -> Result<Value, CommandError> {
        if self.interactive.is_some() && !matches!(command, "launch" | "state" | "cookies" | "close") {
            return Err(CommandError::UnsupportedCommand);
        }
        match command {
            "launch" => self.launch(params),
            "navigate" => self.navigate(params),
            "cookies" => self.cookies(params),
            "add_cookies" => self.add_cookies(params),
            "state" => self.state(),
            "wait" => self.wait(params),
            "set_content" => self.set_content(params),
            "title" => self.title(),
            "new_page" => self.new_page(),
            "close" => self.close(),
            _ => Err(CommandError::UnsupportedCommand),
        }
    }

    fn launch(&mut self, params: &Value) -> Result<Value, CommandError> {
        if self.browser.is_some() {
            return Err(CommandError::AlreadyLaunched);
        }
        let channel = required_str(params, "channel")?;
        let profile = required_str(params, "profile_dir")?;
        if profile.is_empty() {
            return Err(CommandError::InvalidRequest);
        }
        let headless = optional_bool(params, "headless", false)?;
        let timeout_ms = optional_u64(params, "timeout_ms", 12_000, 1_000, 60_000)?;
        let timeout = Duration::from_millis(timeout_ms);
        let profile = PathBuf::from(profile);
        let origin = match params.get("start_origin") {
            None => None,
            Some(Value::String(origin)) if !headless => Some(origin.as_str()),
            _ => return Err(CommandError::InvalidRequest),
        };
        let interactive = origin.map(|url| InteractiveWindow::new(url, timeout)).transpose()?;
        let browser = BrowserProcess::launch(channel, &profile, headless, origin, timeout)?;
        let port = browser.port();
        let path = browser.ws_path().to_owned();
        let cdp = match Cdp::connect(port, &path, timeout) {
            Ok(cdp) => cdp,
            Err(_) => return Err(CommandError::LaunchFailed),
        };
        self.browser = Some(browser);
        self.cdp = Some(cdp);
        self.closed = false;
        self.pages.clear();
        self.active = 0;
        self.interactive = interactive;
        if self.interactive.is_some() {
            return Ok(json!({"channel": channel, "headless": false, "start_origin": origin}));
        }
        if let Err(error) = self.initialize_page() {
            self.shutdown_browser(false);
            return Err(error);
        }
        Ok(json!({"channel": channel, "headless": headless}))
    }

    fn initialize_page(&mut self) -> Result<(), CommandError> {
        self.cdp_call(
            "Target.setDiscoverTargets",
            None,
            json!({"discover": true}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let targets = self.cdp_call(
            "Target.getTargets",
            None,
            json!({}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let mut target_id = None;
        let mut initial = None;
        if let Some(infos) = targets.get("targetInfos").and_then(Value::as_array) {
            for info in infos {
                if info.get("type").and_then(Value::as_str) == Some("page") {
                    if let Some(id) = info.get("targetId").and_then(Value::as_str) {
                        if !id.is_empty() {
                            target_id = Some(id.to_owned());
                            initial = Some(info.clone());
                            break;
                        }
                    }
                }
            }
        }
        let target_id = match target_id {
            Some(id) => id,
            None => {
                let created = self.cdp_call(
                    "Target.createTarget",
                    None,
                    json!({"url": "about:blank"}),
                    CDP_COMMAND_TIMEOUT,
                )?;
                created
                    .get("targetId")
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .ok_or(CommandError::Internal)?
            }
        };
        let mut page = self.attach_page(&target_id)?;
        if let Some(info) = initial {
            apply_target_info(&mut page, &info);
        }
        self.pages.push(page);
        self.active = 0;
        self.drain_events();
        if let Err(error) = self.refresh_metadata() {
            if error == CommandError::BrowserClosed {
                return Err(error);
            }
        }
        Ok(())
    }

    fn attach_session(&mut self, target_id: &str) -> Result<String, CommandError> {
        let attached = self.cdp_call(
            "Target.attachToTarget",
            None,
            json!({"targetId": target_id, "flatten": true}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let session_id = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty() && id.len() <= 256)
            .map(str::to_owned)
            .ok_or(CommandError::Internal)?;
        Ok(session_id)
    }

    fn attach_page(&mut self, target_id: &str) -> Result<PageTarget, CommandError> {
        let session_id = self.attach_session(target_id)?;
        self.cdp_call("Page.enable", Some(&session_id), json!({}), CDP_COMMAND_TIMEOUT)?;
        self.cdp_call(
            "Page.setLifecycleEventsEnabled",
            Some(&session_id),
            json!({"enabled": true}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let tree = self.cdp_call(
            "Page.getFrameTree",
            Some(&session_id),
            json!({}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let frame_id = tree
            .get("frameTree")
            .and_then(|tree| tree.get("frame"))
            .and_then(|frame| frame.get("id"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or(CommandError::Internal)?;
        let mut page = PageTarget {
            target_id: target_id.to_owned(),
            session_id,
            frame_id,
            loader_id: String::new(),
            committed: false,
            dom_loaded: false,
            loaded: false,
            url: String::new(),
            title: String::new(),
        };
        match self.cdp_call(
            "Target.getTargetInfo",
            None,
            json!({"targetId": target_id}),
            CDP_COMMAND_TIMEOUT,
        ) {
            Ok(info) => {
                if let Some(target_info) = info.get("targetInfo") {
                    apply_target_info(&mut page, target_info);
                }
            }
            Err(CommandError::BrowserClosed) => return Err(CommandError::BrowserClosed),
            Err(_) => {}
        }
        Ok(page)
    }

    fn navigate(&mut self, params: &Value) -> Result<Value, CommandError> {
        let url = required_str(params, "url")?;
        validate_url(url)?;
        let wait_until = match params.get("wait_until") {
            None | Some(Value::Null) => "load",
            Some(value) => value.as_str().ok_or(CommandError::InvalidRequest)?,
        };
        if !matches!(wait_until, "commit" | "domcontentloaded" | "load") {
            return Err(CommandError::InvalidRequest);
        }
        let timeout_ms = optional_u64(params, "timeout_ms", 30_000, 100, 120_000)?;
        self.ensure_open()?;
        self.drain_events();
        let timeout = Duration::from_millis(timeout_ms);
        let deadline = Instant::now() + timeout;
        let index = self.active_index().ok_or(CommandError::PageUnavailable)?;
        {
            let page = &mut self.pages[index];
            page.committed = false;
            page.dom_loaded = false;
            page.loaded = false;
        }
        let session_id = self.pages[index].session_id.clone();
        let result = match self.cdp_call(
            "Page.navigate",
            Some(&session_id),
            json!({"url": url}),
            timeout.min(Duration::from_secs(10)),
        ) {
            Ok(result) => result,
            Err(CommandError::Timeout) => return Err(CommandError::NavigationTimeout),
            Err(CommandError::Internal) => return Err(CommandError::NavigationFailed),
            Err(error) => return Err(error),
        };
        if let Some(error_text) = result.get("errorText").and_then(Value::as_str) {
            if !error_text.is_empty() {
                return Err(CommandError::NavigationFailed);
            }
        }
        loop {
            self.drain_events();
            if self.closed || self.process_exited() || self.pages.is_empty() {
                self.mark_closed();
                return Err(CommandError::BrowserClosed);
            }
            let index = self.active_index().ok_or(CommandError::PageUnavailable)?;
            let page = &self.pages[index];
            let ready = match wait_until {
                "commit" => page.committed,
                "domcontentloaded" => page.dom_loaded || page.loaded,
                _ => page.loaded,
            };
            if ready {
                return Ok(json!({"url": page.url}));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(CommandError::NavigationTimeout);
            }
            let slice = (deadline - now).min(Duration::from_millis(50));
            match self.pump_events(slice) {
                Ok(()) => {}
                Err(CommandError::BrowserClosed) => {
                    self.mark_closed();
                    return Err(CommandError::BrowserClosed);
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn cookies(&mut self, params: &Value) -> Result<Value, CommandError> {
        let values = params
            .get("urls")
            .and_then(Value::as_array)
            .ok_or(CommandError::InvalidRequest)?;
        if values.is_empty() || values.len() > 16 {
            return Err(CommandError::InvalidRequest);
        }
        let mut urls = Vec::with_capacity(values.len());
        for value in values {
            let url = value.as_str().ok_or(CommandError::InvalidRequest)?;
            validate_url(url)?;
            urls.push(url.to_owned());
        }
        let session_id = if let Some(window) = &self.interactive {
            let Some(target) = window.returned_target.clone() else {
                return Ok(json!({"cookies": []}));
            };
            self.attach_session(&target)?
        } else {
            self.ensure_open()?;
            self.active_session_id()?
        };
        let response = self.cdp_call(
            "Network.getCookies",
            Some(&session_id),
            json!({"urls": urls}),
            CDP_COMMAND_TIMEOUT,
        );
        if self.interactive.is_some() {
            let _ = self.cdp_call(
                "Target.detachFromTarget",
                None,
                json!({"sessionId": session_id}),
                Duration::from_secs(1),
            );
            self.drain_events();
        }
        let result = match response {
            Ok(result) => result,
            Err(CommandError::Internal) => return Err(CommandError::InvalidCookies),
            Err(error) => return Err(error),
        };
        let cookies = result
            .get("cookies")
            .and_then(Value::as_array)
            .ok_or(CommandError::InvalidCookies)?;
        if cookies.len() > MAX_COOKIES {
            return Err(CommandError::InvalidCookies);
        }
        let mut out = Vec::with_capacity(cookies.len());
        for cookie in cookies {
            let Some(object) = cookie.as_object() else {
                continue;
            };
            let Some(name) = object.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(value) = object.get("value").and_then(Value::as_str) else {
                continue;
            };
            let Some(domain) = object.get("domain").and_then(Value::as_str) else {
                continue;
            };
            if name.is_empty()
                || name.len() > 128
                || value.len() > 4096
                || domain.is_empty()
                || domain.len() > 255
            {
                continue;
            }
            let mut item = Map::new();
            item.insert("name".to_owned(), json!(name));
            item.insert("value".to_owned(), json!(value));
            item.insert("domain".to_owned(), json!(domain));
            if let Some(path) = object.get("path").and_then(Value::as_str) {
                item.insert("path".to_owned(), json!(path));
            }
            if let Some(secure) = object.get("secure").and_then(Value::as_bool) {
                item.insert("secure".to_owned(), json!(secure));
            }
            if let Some(http_only) = object.get("httpOnly").and_then(Value::as_bool) {
                item.insert("httpOnly".to_owned(), json!(http_only));
            }
            out.push(Value::Object(item));
        }
        Ok(json!({"cookies": out}))
    }

    fn add_cookies(&mut self, params: &Value) -> Result<Value, CommandError> {
        let values = params
            .get("cookies")
            .and_then(Value::as_array)
            .ok_or(CommandError::InvalidRequest)?;
        if values.len() > MAX_COOKIE_INPUT {
            return Err(CommandError::InvalidCookies);
        }
        if values.is_empty() {
            self.ensure_open()?;
            return Ok(json!({"added": 0}));
        }
        let mut cookies = Vec::with_capacity(values.len());
        for value in values {
            let cookie = validate_cookie(value)?;
            cookies.push(cookie);
        }
        self.ensure_open()?;
        let session_id = self.active_session_id()?;
        match self.cdp_call(
            "Network.setCookies",
            Some(&session_id),
            json!({"cookies": cookies}),
            CDP_COMMAND_TIMEOUT,
        ) {
            Ok(_) => Ok(json!({"added": values.len()})),
            Err(CommandError::Internal) => Err(CommandError::InvalidCookies),
            Err(error) => Err(error),
        }
    }

    fn state(&mut self) -> Result<Value, CommandError> {
        if self.browser.is_none() {
            return Err(CommandError::NotLaunched);
        }
        if self.closed || self.process_exited() {
            self.mark_closed();
            return Ok(closed_state());
        }
        if self.interactive.is_some() {
            let targets = self.cdp_call("Target.getTargets", None, json!({}), CDP_COMMAND_TIMEOUT)?;
            self.drain_events();
            return self.interactive.as_mut().ok_or(CommandError::Internal)?.observe(&targets);
        }
        match self.pump_events(Duration::from_millis(1)) {
            Ok(()) => {}
            Err(CommandError::BrowserClosed) => {
                self.mark_closed();
                return Ok(closed_state());
            }
            Err(error) => return Err(error),
        }
        if self.closed || self.pages.is_empty() {
            self.mark_closed();
            return Ok(closed_state());
        }
        let targets = match self.cdp_call(
            "Target.getTargets",
            None,
            json!({}),
            Duration::from_secs(3),
        ) {
            Ok(targets) => targets,
            Err(CommandError::BrowserClosed) => {
                self.mark_closed();
                return Ok(closed_state());
            }
            Err(error) => return Err(error),
        };
        // Target-destroyed notifications can arrive while the request is in
        // flight; apply them before deciding whether the window is still open.
        self.drain_events();
        if self.closed || self.process_exited() || self.pages.is_empty() {
            self.mark_closed();
            return Ok(closed_state());
        }
        let Some(target_id) = self.active_page().map(|page| page.target_id.clone()) else {
            self.mark_closed();
            return Ok(closed_state());
        };
        let alive = targets
            .get("targetInfos")
            .and_then(Value::as_array)
            .is_some_and(|infos| {
                infos.iter().any(|info| {
                    info.get("targetId").and_then(Value::as_str) == Some(target_id.as_str())
                        && info.get("type").and_then(Value::as_str) == Some("page")
                })
            });
        if !alive {
            self.remove_target(&target_id);
            if self.pages.is_empty() {
                self.mark_closed();
                return Ok(closed_state());
            }
            self.active = self.active.min(self.pages.len() - 1);
        }
        match self.refresh_metadata() {
            Ok(()) => {}
            Err(CommandError::BrowserClosed) => {
                self.mark_closed();
                return Ok(closed_state());
            }
            Err(error) => return Err(error),
        }
        self.drain_events();
        if self.closed || self.pages.is_empty() {
            self.mark_closed();
            return Ok(closed_state());
        }
        let (url, title) = self
            .active_page()
            .map(|page| (page.url.clone(), page.title.clone()))
            .unwrap_or_default();
        Ok(json!({"open": true, "url": url, "title": title}))
    }

    fn wait(&mut self, params: &Value) -> Result<Value, CommandError> {
        if self.browser.is_none() {
            return Err(CommandError::NotLaunched);
        }
        let milliseconds = optional_u64(params, "ms", 0, 0, 5_000)?;
        let deadline = Instant::now() + Duration::from_millis(milliseconds);
        loop {
            if self.closed || self.process_exited() || self.pages.is_empty() {
                self.mark_closed();
                return Ok(json!({"open": false}));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(json!({"open": true}));
            }
            let slice = (deadline - now).min(Duration::from_millis(10));
            match self.pump_events(slice) {
                Ok(()) => {}
                Err(CommandError::BrowserClosed) => {
                    self.mark_closed();
                    return Ok(json!({"open": false}));
                }
                Err(error) => return Err(error),
            }
            if self.closed || self.pages.is_empty() {
                self.mark_closed();
                return Ok(json!({"open": false}));
            }
        }
    }

    fn set_content(&mut self, params: &Value) -> Result<Value, CommandError> {
        let html = required_str(params, "html")?;
        if html.len() > 1_048_576 {
            return Err(CommandError::InvalidRequest);
        }
        self.ensure_open()?;
        let (session_id, frame_id) = {
            let index = self.active_index().ok_or(CommandError::PageUnavailable)?;
            let page = &self.pages[index];
            (page.session_id.clone(), page.frame_id.clone())
        };
        match self.cdp_call(
            "Page.setDocumentContent",
            Some(&session_id),
            json!({"frameId": frame_id, "html": html}),
            CDP_COMMAND_TIMEOUT,
        ) {
            Ok(_) => {}
            Err(CommandError::Internal) => return Err(CommandError::PageUnavailable),
            Err(error) => return Err(error),
        }
        let expected = html_title(html);
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            match self.refresh_metadata() {
                Ok(()) => {
                    let current = self
                        .active_page()
                        .map(|page| page.title.clone())
                        .unwrap_or_default();
                    match expected.as_deref() {
                        Some(expected_title) if current == expected_title => break,
                        None if !current.is_empty() => break,
                        _ => {}
                    }
                }
                Err(CommandError::BrowserClosed) => return Err(CommandError::BrowserClosed),
                Err(
                    CommandError::Timeout | CommandError::Internal | CommandError::PageUnavailable,
                ) => {}
                Err(error) => return Err(error),
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let slice = (deadline - now).min(Duration::from_millis(25));
            match self.pump_events(slice) {
                Ok(()) => {}
                Err(CommandError::BrowserClosed) => return Err(CommandError::BrowserClosed),
                Err(error) => return Err(error),
            }
            if self.closed || self.process_exited() {
                self.mark_closed();
                return Err(CommandError::BrowserClosed);
            }
        }
        let (url, title) = self
            .active_page()
            .map(|page| (page.url.clone(), page.title.clone()))
            .unwrap_or_default();
        Ok(json!({"url": url, "title": title}))
    }

    fn title(&mut self) -> Result<Value, CommandError> {
        self.ensure_open()?;
        match self.pump_events(Duration::from_millis(1)) {
            Ok(()) => {}
            Err(CommandError::BrowserClosed) => {
                self.mark_closed();
                return Err(CommandError::BrowserClosed);
            }
            Err(error) => return Err(error),
        }
        match self.refresh_metadata() {
            Ok(()) => {}
            Err(CommandError::BrowserClosed) => {
                self.mark_closed();
                return Err(CommandError::BrowserClosed);
            }
            Err(_) => {}
        }
        let title = self
            .active_page()
            .map(|page| page.title.clone())
            .unwrap_or_default();
        Ok(json!({"title": title}))
    }

    fn new_page(&mut self) -> Result<Value, CommandError> {
        self.ensure_open()?;
        let created = self.cdp_call(
            "Target.createTarget",
            None,
            json!({"url": "about:blank"}),
            CDP_COMMAND_TIMEOUT,
        )?;
        let target_id = created
            .get("targetId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or(CommandError::Internal)?;
        let page = self.attach_page(&target_id)?;
        let url = page.url.clone();
        let title = page.title.clone();
        self.pages.push(page);
        self.active = self.pages.len() - 1;
        self.drain_events();
        Ok(json!({"url": url, "title": title}))
    }

    fn close(&mut self) -> Result<Value, CommandError> {
        if self.browser.is_some() {
            self.shutdown_browser(true);
        } else {
            self.closed = true;
        }
        Ok(json!({"closed": true}))
    }

    fn ensure_open(&mut self) -> Result<(), CommandError> {
        if self.browser.is_none() {
            return Err(CommandError::NotLaunched);
        }
        if self.closed || self.process_exited() {
            self.mark_closed();
            return Err(CommandError::BrowserClosed);
        }
        if self.pages.is_empty() {
            self.mark_closed();
            return Err(CommandError::BrowserClosed);
        }
        if self.active >= self.pages.len() {
            self.active = self.pages.len() - 1;
        }
        Ok(())
    }

    fn active_index(&self) -> Option<usize> {
        (!self.pages.is_empty() && self.active < self.pages.len()).then_some(self.active)
    }

    fn active_page(&self) -> Option<&PageTarget> {
        self.active_index().map(|index| &self.pages[index])
    }

    fn active_session_id(&self) -> Result<String, CommandError> {
        self.active_page()
            .map(|page| page.session_id.clone())
            .ok_or(CommandError::PageUnavailable)
    }

    fn process_exited(&mut self) -> bool {
        match self.browser.as_mut() {
            Some(browser) => browser.is_exited(),
            None => true,
        }
    }

    fn mark_closed(&mut self) {
        self.closed = true;
        if let Some(cdp) = self.cdp.as_mut() {
            cdp.shutdown();
        }
    }

    fn shutdown_browser(&mut self, graceful: bool) {
        self.closed = true;
        if let Some(cdp) = self.cdp.as_mut() {
            if graceful {
                let _ = cdp.call("Browser.close", None, json!({}), Duration::from_millis(1500));
            }
            cdp.shutdown();
        }
        self.cdp = None;
        self.interactive = None;
        if let Some(mut browser) = self.browser.take() {
            if graceful {
                browser.terminate(Duration::from_secs(5));
            }
        }
        self.pages.clear();
        self.active = 0;
    }

    fn cdp_call(
        &mut self,
        method: &str,
        session: Option<&str>,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, CommandError> {
        let result = match self.cdp.as_mut() {
            Some(cdp) => cdp.call(method, session, params, timeout),
            None => return Err(CommandError::BrowserClosed),
        };
        match result {
            Ok(value) => Ok(value),
            Err(CdpError::Closed | CdpError::Io) => {
                self.closed = true;
                Err(CommandError::BrowserClosed)
            }
            Err(CdpError::Timeout) => Err(CommandError::Timeout),
            Err(CdpError::CommandFailed) => Err(CommandError::Internal),
            Err(CdpError::Protocol) => Err(CommandError::Internal),
        }
    }

    fn drain_events(&mut self) {
        loop {
            let event = self.cdp.as_mut().and_then(Cdp::take_event);
            let Some(event) = event else {
                break;
            };
            self.apply_event(&event);
        }
    }

    fn pump_events(&mut self, wait: Duration) -> Result<(), CommandError> {
        self.drain_events();
        let result = match self.cdp.as_mut() {
            Some(cdp) => cdp.pump(wait),
            None => return Err(CommandError::BrowserClosed),
        };
        match result {
            Ok(_) => {
                self.drain_events();
                Ok(())
            }
            Err(CdpError::Closed | CdpError::Io) => {
                self.mark_closed();
                Err(CommandError::BrowserClosed)
            }
            Err(_) => Err(CommandError::Internal),
        }
    }

    fn refresh_metadata(&mut self) -> Result<(), CommandError> {
        let (session_id, target_id) = {
            let page = self.active_page().ok_or(CommandError::PageUnavailable)?;
            (page.session_id.clone(), page.target_id.clone())
        };
        let info = match self.cdp_call(
            "Target.getTargetInfo",
            None,
            json!({"targetId": target_id}),
            Duration::from_secs(3),
        ) {
            Ok(info) => Some(info),
            Err(CommandError::BrowserClosed) => return Err(CommandError::BrowserClosed),
            Err(_) => None,
        };
        let history = match self.cdp_call(
            "Page.getNavigationHistory",
            Some(&session_id),
            json!({}),
            Duration::from_secs(3),
        ) {
            Ok(history) => Some(history),
            Err(CommandError::BrowserClosed) => return Err(CommandError::BrowserClosed),
            Err(_) => None,
        };
        if info.is_none() && history.is_none() {
            // A closing target can reject both metadata reads before its
            // destruction event arrives. Keep cached metadata; `state` checks
            // target liveness and the next poll reports the closed window.
            return Ok(());
        }
        let Some(index) = self.active_index() else {
            return Err(CommandError::PageUnavailable);
        };
        let page = &mut self.pages[index];
        if let Some(info) = info {
            if let Some(target_info) = info.get("targetInfo") {
                apply_target_info(page, target_info);
            }
        }
        if let Some(history) = history {
            let current = history
                .get("currentIndex")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if let Some(entry) = history
                .get("entries")
                .and_then(Value::as_array)
                .and_then(|entries| entries.get(current))
            {
                if let Some(url) = entry.get("url").and_then(Value::as_str) {
                    if !url.is_empty() {
                        page.url = url.to_owned();
                    }
                }
                if let Some(title) = entry.get("title").and_then(Value::as_str) {
                    if !title.is_empty() {
                        page.title = title.to_owned();
                    }
                }
            }
        }
        Ok(())
    }

    fn apply_event(&mut self, event: &Value) {
        let method = event.get("method").and_then(Value::as_str).unwrap_or("");
        let params = event.get("params").unwrap_or(&Value::Null);
        match method {
            "Target.targetDestroyed" => {
                if let Some(target_id) = params.get("targetId").and_then(Value::as_str) {
                    let target_id = target_id.to_owned();
                    self.remove_target(&target_id);
                }
                return;
            }
            "Target.detachedFromTarget" => {
                if let Some(session_id) = params.get("sessionId").and_then(Value::as_str) {
                    let session_id = session_id.to_owned();
                    let found = self
                        .pages
                        .iter()
                        .position(|page| page.session_id == session_id);
                    if let Some(index) = found {
                        self.pages.remove(index);
                        if self.pages.is_empty() {
                            self.active = 0;
                            self.closed = true;
                        } else if self.active >= self.pages.len() {
                            self.active = self.pages.len() - 1;
                        }
                    }
                }
                return;
            }
            "Target.targetCrashed" => {
                if let Some(target_id) = params.get("targetId").and_then(Value::as_str) {
                    let target_id = target_id.to_owned();
                    self.remove_target(&target_id);
                }
                return;
            }
            _ => {}
        }
        let Some(session_id) = event.get("sessionId").and_then(Value::as_str) else {
            return;
        };
        let Some(index) = self
            .pages
            .iter()
            .position(|page| page.session_id == session_id)
        else {
            return;
        };
        match method {
            "Page.frameStartedNavigating" => {
                let frame_id = params.get("frameId").and_then(Value::as_str);
                let matches_main = self.pages[index]
                    .frame_id
                    .is_empty()
                    .then_some(true)
                    .unwrap_or(frame_id == Some(self.pages[index].frame_id.as_str()));
                if matches_main {
                    let loader_id = params
                        .get("loaderId")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    let page = &mut self.pages[index];
                    page.committed = false;
                    page.dom_loaded = false;
                    page.loaded = false;
                    if let Some(loader_id) = loader_id {
                        if !loader_id.is_empty() {
                            page.loader_id = loader_id;
                        }
                    }
                }
            }
            "Page.frameNavigated" => {
                let Some(frame) = params.get("frame").and_then(Value::as_object) else {
                    return;
                };
                let main_frame = frame.get("parentId").and_then(Value::as_str).is_none();
                if main_frame {
                    let page = &mut self.pages[index];
                    if let Some(frame_id) = frame.get("id").and_then(Value::as_str) {
                        if !frame_id.is_empty() {
                            page.frame_id = frame_id.to_owned();
                        }
                    }
                    if let Some(loader_id) = frame.get("loaderId").and_then(Value::as_str) {
                        if !loader_id.is_empty() {
                            page.loader_id = loader_id.to_owned();
                        }
                    }
                    if let Some(url) = frame.get("url").and_then(Value::as_str) {
                        page.url = url.to_owned();
                    }
                    if let Some(title) = frame.get("title").and_then(Value::as_str) {
                        if !title.is_empty() {
                            page.title = title.to_owned();
                        }
                    }
                    page.committed = true;
                }
            }
            "Page.lifecycleEvent" => {
                let frame_matches = match params.get("frameId").and_then(Value::as_str) {
                    Some(frame_id) => frame_id == self.pages[index].frame_id,
                    None => true,
                };
                if !frame_matches {
                    return;
                }
                let event_loader = params.get("loaderId").and_then(Value::as_str);
                let name = params.get("name").and_then(Value::as_str);
                let page = &mut self.pages[index];
                if let Some(loader_id) = event_loader {
                    if page.loader_id.is_empty() {
                        page.loader_id = loader_id.to_owned();
                    } else if page.loader_id != loader_id {
                        return;
                    }
                }
                match name {
                    Some("DOMContentLoaded") => {
                        page.committed = true;
                        page.dom_loaded = true;
                    }
                    Some("load") => {
                        page.committed = true;
                        page.loaded = true;
                    }
                    _ => {}
                }
            }
            "Page.domContentEventFired" => {
                let page = &mut self.pages[index];
                page.committed = true;
                page.dom_loaded = true;
            }
            "Page.loadEventFired" => {
                let page = &mut self.pages[index];
                page.committed = true;
                page.loaded = true;
            }
            _ => {}
        }
    }

    fn remove_target(&mut self, target_id: &str) {
        let before = self.pages.len();
        self.pages.retain(|page| page.target_id != target_id);
        if self.pages.len() == before {
            return;
        }
        if self.pages.is_empty() {
            self.active = 0;
            self.closed = true;
        } else if self.active >= self.pages.len() {
            self.active = self.pages.len() - 1;
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.browser.is_some() {
            self.shutdown_browser(false);
        }
    }
}

fn closed_state() -> Value {
    json!({"open": false, "url": "", "title": ""})
}

fn apply_target_info(page: &mut PageTarget, info: &Value) {
    if let Some(url) = info.get("url").and_then(Value::as_str) {
        if !url.is_empty() {
            page.url = url.to_owned();
        }
    }
    if let Some(title) = info.get("title").and_then(Value::as_str) {
        if !title.is_empty() {
            page.title = title.to_owned();
        }
    }
}

fn required_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, CommandError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or(CommandError::InvalidRequest)
}

fn optional_bool(params: &Value, key: &str, default: bool) -> Result<bool, CommandError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => value.as_bool().ok_or(CommandError::InvalidRequest),
    }
}

fn optional_u64(
    params: &Value,
    key: &str,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, CommandError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(value) => {
            let number = value.as_u64().ok_or(CommandError::InvalidRequest)?;
            if !(min..=max).contains(&number) {
                return Err(CommandError::InvalidRequest);
            }
            Ok(number)
        }
    }
}

fn validate_url(url: &str) -> Result<(), CommandError> {
    if url.is_empty()
        || url.len() > 4096
        || url.chars().any(char::is_control)
        || url.chars().any(char::is_whitespace)
    {
        return Err(CommandError::InvalidUrl);
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(CommandError::InvalidUrl);
    };
    if !matches!(scheme, "http" | "https") || rest.is_empty() || rest.starts_with('/') {
        return Err(CommandError::InvalidUrl);
    }
    Ok(())
}

fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
        })
}

fn valid_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 4096
        && !value.contains(';')
        && !value.chars().any(|character| {
            let code = character as u32;
            code < 0x20 || code == 0x7f
        })
}

fn validate_cookie(value: &Value) -> Result<Value, CommandError> {
    let object = value.as_object().ok_or(CommandError::InvalidCookies)?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .ok_or(CommandError::InvalidCookies)?;
    let cookie_value = object
        .get("value")
        .and_then(Value::as_str)
        .ok_or(CommandError::InvalidCookies)?;
    if !valid_cookie_name(name) || !valid_cookie_value(cookie_value) {
        return Err(CommandError::InvalidCookies);
    }
    let url = object.get("url").and_then(Value::as_str);
    let domain = object.get("domain").and_then(Value::as_str);
    if url.is_none() == domain.is_none() {
        return Err(CommandError::InvalidCookies);
    }
    let mut cookie = Map::new();
    cookie.insert("name".to_owned(), json!(name));
    cookie.insert("value".to_owned(), json!(cookie_value));
    if let Some(url) = url {
        validate_url(url)?;
        if url.len() > 2048 {
            return Err(CommandError::InvalidCookies);
        }
        cookie.insert("url".to_owned(), json!(url));
    } else if let Some(domain) = domain {
        if domain.is_empty()
            || domain.len() > 255
            || domain.chars().any(|character| {
                character.is_control() || character.is_whitespace()
            })
        {
            return Err(CommandError::InvalidCookies);
        }
        cookie.insert("domain".to_owned(), json!(domain));
        let path = match object.get("path") {
            None | Some(Value::Null) => "/",
            Some(value) => value.as_str().ok_or(CommandError::InvalidCookies)?,
        };
        if path.is_empty()
            || path.len() > 2048
            || !path.starts_with('/')
            || path.chars().any(char::is_control)
        {
            return Err(CommandError::InvalidCookies);
        }
        cookie.insert("path".to_owned(), json!(path));
    }
    for key in ["secure", "httpOnly"] {
        if let Some(value) = object.get(key) {
            if !value.is_null() {
                let flag = value.as_bool().ok_or(CommandError::InvalidCookies)?;
                cookie.insert(key.to_owned(), json!(flag));
            }
        }
    }
    Ok(Value::Object(cookie))
}

fn html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let after = start + "<title".len();
    let open_end = lower[after..].find('>')? + after + 1;
    let close = lower[open_end..].find("</title>")? + open_end;
    let title = html[open_end..close].trim();
    (!title.is_empty()).then(|| title.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_start_accepts_only_an_https_origin() {
        for url in [
            "--flag", "https:///", "http://example.test/", "https://example.test/path",
            "https://a@b/", "https://example.test/?state=private", "https://a.b/#private",
        ] {
            assert!(InteractiveWindow::new(url, Duration::ZERO).is_err());
        }
        let mut session = Session::new();
        let launch = json!({"channel":"chrome","profile_dir":"fixture","headless":true,
                            "start_origin":"https://example.test/"});
        assert_eq!(session.launch(&launch), Err(CommandError::InvalidRequest));
    }

    #[test]
    fn manual_window_follows_recovery_and_redacts_redirects() {
        let origin = "https://account.example.test/";
        let mut window = InteractiveWindow::new(origin, Duration::from_secs(5)).unwrap();
        let empty = json!({"targetInfos":[]});
        assert_eq!(window.observe(&empty).unwrap()["open"], true);
        let auth = json!({"type":"page","targetId":"auth","url":"https://sign.example.test/"});
        let recovery = json!({"type":"page","targetId":"other","url":"https://account.example.test.fake/"});
        let frame = json!({"type":"iframe","targetId":"frame","url":origin});
        for tabs in [json!([auth, recovery]), json!([recovery, frame])] {
            let state = window.observe(&json!({"targetInfos":tabs})).unwrap();
            assert_eq!(state, json!({"open":true,"url":"","title":""}));
            assert!(window.returned_target.is_none());
        }
        let returned = json!({"type":"page","targetId":"new","title":"private",
                              "url":"https://account.example.test/return?code=private"});
        let state = window.observe(&json!({"targetInfos":[recovery,returned]})).unwrap();
        assert_eq!(state, json!({"open":true,"url":origin,"title":""}));
        assert_eq!(window.returned_target.as_deref(), Some("new"));
        assert_eq!(window.observe(&empty).unwrap(), closed_state());
        assert!(window.returned_target.is_none());
    }

    #[test]
    fn extracts_only_complete_title_elements() {
        assert_eq!(
            html_title("<html><head><title>Peaks Rune</title></head></html>").as_deref(),
            Some("Peaks Rune")
        );
        assert_eq!(html_title("<title>  spaced  </title>").as_deref(), Some("spaced"));
        assert_eq!(html_title("<html><title></title></html>"), None);
        assert_eq!(html_title("<html><body>no title</body></html>"), None);
        assert_eq!(html_title("<title>unterminated"), None);
    }

    #[test]
    fn validates_narrow_urls_only() {
        assert_eq!(validate_url("https://account.riotgames.com/"), Ok(()));
        assert_eq!(validate_url("http://127.0.0.1:1234/fixture"), Ok(()));
        for bad in [
            "",
            "file:///C:/Windows",
            "javascript:alert(1)",
            "data:text/html,<title>x</title>",
            "https://exa mple.test/",
            "https://example.test/\n",
            "https:///missing-host",
            "ftp://example.test/",
        ] {
            assert_eq!(validate_url(bad), Err(CommandError::InvalidUrl), "{bad}");
        }
    }

    #[test]
    fn validates_cookie_input_without_accepting_ambiguous_shapes() {
        assert!(validate_cookie(&json!({
            "name": "ssid", "value": "synthetic", "url": "https://auth.riotgames.com/",
            "secure": true, "httpOnly": true
        })).is_ok());
        assert!(validate_cookie(&json!({
            "name": "a12l-csrf-prod", "value": "synthetic", "domain": "account.riotgames.com"
        })).is_ok());
        for bad in [
            json!({"name": "ssid", "value": "synthetic"}),
            json!({"name": "ssid", "value": "synthetic", "url": "https://auth.riotgames.com/", "domain": "auth.riotgames.com"}),
            json!({"name": "bad name", "value": "synthetic", "url": "https://auth.riotgames.com/"}),
            json!({"name": "ssid", "value": "a;b", "url": "https://auth.riotgames.com/"}),
            json!({"name": "ssid", "value": "", "url": "https://auth.riotgames.com/"}),
            json!({"name": "ssid", "value": "synthetic", "url": "javascript:alert(1)"}),
            json!({"name": "ssid", "value": "synthetic", "domain": "auth.riotgames.com", "path": "relative"}),
        ] {
            assert!(validate_cookie(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn command_errors_have_stable_codes() {
        assert_eq!(CommandError::BrowserClosed.code(), "browser_closed");
        assert_eq!(
            CommandError::from(BrowserError::InvalidProfile).code(),
            "invalid_profile"
        );
        assert_eq!(
            CommandError::from(BrowserError::UnsupportedChannel).code(),
            "unsupported_channel"
        );
    }
}
