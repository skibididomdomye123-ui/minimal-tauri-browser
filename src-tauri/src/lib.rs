use tauri::webview::PageLoadEvent;
use tauri::{
    Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Webview,
    WebviewBuilder, WebviewUrl, WindowBuilder, WindowEvent,
};

#[cfg(windows)]
const HOME_URL: &str = "http://tauri.localhost/start.html";
#[cfg(not(windows))]
const HOME_URL: &str = "tauri://localhost/start.html";
const SEARCH_BASE: &str = "https://www.google.com/search?q=";
const TOOLBAR_HEIGHT: f64 = 56.0;
const MAX_INPUT_CHARS: usize = 8192;

/// Ad/tracker hosts blocked by the v6 ad-blocking layers (exact list,
/// contract browser-v6). Matching is exact-or-subdomain only (see
/// `is_ad_host`), so lookalikes such as `evilgoogleadservices.com` or
/// `googleadservices.com.evil.com` do NOT match.
const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "google-analytics.com",
    "amazon-adsystem.com",
    "ads.yahoo.com",
    "taboola.com",
    "outbrain.com",
    "mgid.com",
    "criteo.com",
    "criteo.net",
    "quantserve.com",
    "scorecardresearch.com",
    "adsrvr.org",
    "adroll.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "casalemedia.com",
    "adnxs.com",
    "moatads.com",
    "adsafeprotected.com",
    "doubleverify.com",
    "smartadserver.com",
    "contextweb.com",
];

/// Cosmetic ad-blocking script injected into the content webview at
/// document creation (v6 layer 3): hides/removes common ad containers,
/// observes DOM mutations for newly added ad elements, and wraps
/// `window.open` to refuse popups targeting blocked hosts. The same
/// 26 blocked domains are embedded in the JS `window.open` wrapper.
/// Fully defensive (try/catch throughout): it must never throw into
/// or break page JS.
const COSMETIC_JS: &str = r##"(function () {
  try {
    var SELECTORS = 'ins.adsbygoogle,iframe[src*="doubleclick"],iframe[src*="googlesyndication"],iframe[src*="amazon-adsystem"],.ad-container,.ad-banner,[data-ad-slot],[data-ad-client],[id^="google_ads_"],.taboola,.outbrain,ins[data-ad]';
    var BLOCKED = ["doubleclick.net","googlesyndication.com","googleadservices.com","adservice.google.com","google-analytics.com","amazon-adsystem.com","ads.yahoo.com","taboola.com","outbrain.com","mgid.com","criteo.com","criteo.net","quantserve.com","scorecardresearch.com","adsrvr.org","adroll.com","pubmatic.com","rubiconproject.com","openx.net","casalemedia.com","adnxs.com","moatads.com","adsafeprotected.com","doubleverify.com","smartadserver.com","contextweb.com"];
    var AD_SUBSTRINGS = ['doubleclick', 'googlesyndication', 'amazon-adsystem', 'adsbygoogle', 'taboola', 'outbrain'];
    function isBlockedHost(host) {
      try {
        var h = String(host || '').toLowerCase();
        if (h.endsWith('.')) h = h.slice(0, -1);
        for (var i = 0; i < BLOCKED.length; i++) {
          var e = BLOCKED[i];
          if (h === e || h.endsWith('.' + e)) return true;
        }
      } catch (e) {}
      return false;
    }
    function isAdElement(el) {
      try {
        if (!el || el.nodeType !== 1) return false;
        if (el.matches && el.matches(SELECTORS)) return true;
        var tag = el.tagName;
        if (tag === 'INS') {
          var cls = el.className || '';
          if (typeof cls === 'string' && cls.indexOf('adsbygoogle') !== -1) return true;
          if (el.hasAttribute && (el.hasAttribute('data-ad-client') || el.hasAttribute('data-ad-slot'))) return true;
        }
        if (tag === 'IFRAME') {
          var src = '';
          try { src = el.getAttribute('src') || ''; } catch (e) {}
          for (var i = 0; i < AD_SUBSTRINGS.length; i++) {
            if (src.indexOf(AD_SUBSTRINGS[i]) !== -1) return true;
          }
        }
      } catch (e) {}
      return false;
    }
    function removeAd(root) {
      try {
        if (isAdElement(root) && root.parentNode) root.parentNode.removeChild(root);
      } catch (e) {}
    }
    try {
      var style = document.createElement('style');
      style.textContent = SELECTORS + '{display:none!important;visibility:hidden!important;height:0!important;max-height:0!important;margin:0!important;padding:0!important}';
      (document.head || document.documentElement).appendChild(style);
    } catch (e) {}
    var observerStarted = false;
    function startObserver() {
      try {
        if (observerStarted) return;
        var root = document.documentElement || document.body || document;
        if (!root) return;
        observerStarted = true;
        var observer = new MutationObserver(function (mutations) {
          try {
            for (var m = 0; m < mutations.length; m++) {
              var added = mutations[m].addedNodes;
              for (var i = 0; i < added.length; i++) {
                try {
                  var node = added[i];
                  if (!node || node.nodeType !== 1) continue;
                  removeAd(node);
                  if (node.parentNode && node.querySelectorAll) {
                    var found = node.querySelectorAll(SELECTORS);
                    for (var j = found.length - 1; j >= 0; j--) removeAd(found[j]);
                  }
                } catch (e) {}
              }
            }
          } catch (e) {}
        });
        observer.observe(root, { childList: true, subtree: true });
      } catch (e) {}
    }
    try {
      if (document.documentElement) startObserver();
      else document.addEventListener('DOMContentLoaded', startObserver);
    } catch (e) {}
    try {
      var originalOpen = window.open;
      if (originalOpen) {
        window.open = function (url, target, features) {
          try {
            if (url) {
              var host = '';
              try { host = new URL(url, location.href).hostname; } catch (e) {}
              if (host && isBlockedHost(host)) return null;
            }
          } catch (e) {}
          return originalOpen.apply(this, arguments);
        };
      }
    } catch (e) {}
  } catch (e) {}
})();"##;

/// Percent-encode everything except the RFC 3986 unreserved characters
/// `A-Za-z0-9-._~` (space becomes `%20`, non-ASCII bytes are encoded per
/// UTF-8 byte with uppercase hex).
fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

fn search_url(query: &str) -> Result<tauri::Url, String> {
    tauri::Url::parse(&format!("{SEARCH_BASE}{}", percent_encode(query)))
        .map_err(|_| "invalid url".to_string())
}

/// True for `localhost` optionally followed by `:port`, `/path`, `?query`
/// or `#fragment` (case-insensitive). This must be checked before any
/// generic scheme rejection: `localhost:5173/x` has a colon but is not a
/// scheme.
fn is_localhost_like(trimmed: &str) -> bool {
    let lower = trimmed.to_lowercase();
    let Some(rest) = lower.strip_prefix("localhost") else {
        return false;
    };
    if rest.is_empty() || rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('#') {
        return true;
    }
    if let Some(port) = rest.strip_prefix(':') {
        let digits: String = port.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return false;
        }
        let after = &port[digits.len()..];
        return after.is_empty()
            || after.starts_with('/')
            || after.starts_with('?')
            || after.starts_with('#');
    }
    false
}

/// Returns the scheme of a `<scheme>://` prefix, if it is a valid scheme.
fn scheme_before_double_slash(input: &str) -> Option<&str> {
    let idx = input.find("://")?;
    let scheme = &input[..idx];
    let mut chars = scheme.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if first_ok && rest_ok && !scheme.is_empty() {
        Some(scheme)
    } else {
        None
    }
}

/// Normalize raw toolbar input into a URL, per contract `browser-v1`:
/// trim, whitespace -> search, http(s) as-is, dangerous/other schemes
/// rejected, localhost -> http, host-like (contains `.`) -> https,
/// otherwise search.
fn normalize_url(input: &str) -> Result<tauri::Url, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("empty address".to_string());
    }
    if trimmed.chars().count() > MAX_INPUT_CHARS {
        return Err("invalid url".to_string());
    }

    if trimmed.chars().any(char::is_whitespace) {
        return search_url(trimmed);
    }

    let lower = trimmed.to_lowercase();

    if lower.starts_with("http://") || lower.starts_with("https://") {
        return tauri::Url::parse(trimmed).map_err(|_| "invalid url".to_string());
    }

    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
        || lower.starts_with("vbscript:")
    {
        return Err("unsupported scheme".to_string());
    }

    if is_localhost_like(trimmed) {
        return tauri::Url::parse(&format!("http://{trimmed}"))
            .map_err(|_| "invalid url".to_string());
    }

    if let Some(scheme) = scheme_before_double_slash(trimmed) {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err("unsupported scheme".to_string());
        }
    }

    if trimmed.contains('.') {
        return tauri::Url::parse(&format!("https://{trimmed}"))
            .map_err(|_| "invalid url".to_string());
    }

    search_url(trimmed)
}

/// True iff `host` is a blocked ad/tracker host (v6): case-insensitive
/// exact match against `BLOCKED_HOSTS`, or a subdomain of an entry
/// (`host` ends with `.{entry}`). Suffix/prefix lookalikes such as
/// `evilgoogleadservices.com` or `googleadservices.com.evil.com` are
/// NOT blocked. A single trailing `.` (FQDN root dot, V6-L1) is
/// stripped before comparing, so `doubleclick.net.` is blocked;
/// `doubleclick.net..` keeps a trailing dot after one strip and is
/// not blocked (acceptable residual).
fn is_ad_host(host: &str) -> bool {
    let lower = host.to_lowercase();
    let host = lower.strip_suffix('.').unwrap_or(&lower);
    BLOCKED_HOSTS
        .iter()
        .any(|e| host == *e || host.ends_with(&format!(".{e}")))
}

/// True iff the URL's host is a blocked ad host (v6). URLs without a
/// host (`about:blank`, data:, ...) are never blocked by this layer.
fn is_blocked_url(url: &tauri::Url) -> bool {
    url.host_str().map(is_ad_host).unwrap_or(false)
}

/// Content-webview navigation allowlist (v3/F4, amended v4/v6): the exact
/// local start page (`http://tauri.localhost/start.html` on Windows or
/// `tauri://localhost/start.html` elsewhere), or only `http`/`https`/
/// `about` schemes with a host other than `tauri.localhost` (a remote
/// page must not navigate the content webview into the local app origin
/// or to `file:`/custom-protocol URLs). Blocked ad hosts (v6) are
/// rejected first; the start page is unaffected (`tauri.localhost` is
/// not in `BLOCKED_HOSTS`).
fn is_allowed_content_navigation(url: &tauri::Url) -> bool {
    if is_blocked_url(url) {
        return false;
    }
    let is_local_start_page = (url.scheme() == "http"
        && url.host_str() == Some("tauri.localhost")
        && url.path() == "/start.html")
        || (url.scheme() == "tauri"
            && url.host_str() == Some("localhost")
            && url.path() == "/start.html");
    is_local_start_page
        || (matches!(url.scheme(), "http" | "https" | "about")
            && url.host_str() != Some("tauri.localhost"))
}

/// Network ad-blocking layer (v6, Windows): attach a
/// `WebResourceRequested` handler to the content webview's
/// `ICoreWebView2` that synchronously answers requests to blocked ad
/// hosts with an empty `204 No Content` response; all other requests
/// pass through untouched. Based on wry 0.58.2's custom-protocol
/// handler pattern (AddWebResourceRequestedFilter + handler +
/// CreateWebResourceResponse). Non-Windows: documented no-op stub.
/// The toolbar webview is never passed here. Registration token is
/// ignored (handler lives as long as the webview).
fn attach_ad_blocking(content: &Webview) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        use webview2_com::WebResourceRequestedEventHandler;
        use windows_core::{HSTRING, PWSTR};

        let _ = content.with_webview(move |platform| {
            let env = platform.environment();
            if let Ok(core) = unsafe { platform.controller().CoreWebView2() } {
                unsafe {
                    let _ = core.AddWebResourceRequestedFilter(
                        &HSTRING::from("*"),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    );
                    let handler =
                        WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                            let Some(args) = args else {
                                return Ok(());
                            };
                            let request = args.Request()?;
                            let mut uri = PWSTR::null();
                            request.Uri(&mut uri)?;
                            // take_pwstr copies the PWSTR and frees it
                            // with CoTaskMemFree (webview2-com pattern).
                            let uri = webview2_com::take_pwstr(uri);
                            if let Ok(url) = tauri::Url::parse(&uri) {
                                if is_blocked_url(&url) {
                                    let response = env.CreateWebResourceResponse(
                                        None,
                                        204,
                                        &HSTRING::from("No Content"),
                                        &HSTRING::from(""),
                                    )?;
                                    args.SetResponse(&response)?;
                                }
                            }
                            Ok(())
                        }));
                    let mut token: i64 = 0;
                    let _ = core.add_WebResourceRequested(&handler, &mut token);
                }
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = content;
    }
}

fn content_webview(app: &tauri::AppHandle) -> Result<Webview, String> {
    app.get_webview("content")
        .ok_or_else(|| "content webview not ready".to_string())
}

#[tauri::command]
async fn navigate_to(
    target: String,
    webview: Webview,
    app: tauri::AppHandle,
) -> Result<String, String> {
    if webview.label() != "toolbar" {
        return Err("forbidden".to_string());
    }
    let url = normalize_url(&target)?;
    let result = url.to_string();
    content_webview(&app)?
        .navigate(url)
        .map_err(|_| "navigation failed".to_string())?;
    Ok(result)
}

#[tauri::command]
async fn go_back(webview: Webview, app: tauri::AppHandle) -> Result<(), String> {
    if webview.label() != "toolbar" {
        return Err("forbidden".into());
    }
    // tauri 2.13 `Webview` has no `go_back()` method; evaluating the static
    // `history.back()` script in the content webview is the equivalent
    // host-side navigation (no user input is interpolated).
    content_webview(&app)?
        .eval("history.back();")
        .map_err(|_| "navigation failed".to_string())
}

#[tauri::command]
async fn go_forward(webview: Webview, app: tauri::AppHandle) -> Result<(), String> {
    if webview.label() != "toolbar" {
        return Err("forbidden".into());
    }
    content_webview(&app)?
        .eval("history.forward();")
        .map_err(|_| "navigation failed".to_string())
}

#[tauri::command]
async fn reload_page(webview: Webview, app: tauri::AppHandle) -> Result<(), String> {
    if webview.label() != "toolbar" {
        return Err("forbidden".into());
    }
    content_webview(&app)?
        .reload()
        .map_err(|_| "navigation failed".to_string())
}

#[tauri::command]
async fn go_home(webview: Webview, app: tauri::AppHandle) -> Result<String, String> {
    if webview.label() != "toolbar" {
        return Err("forbidden".to_string());
    }
    let url = tauri::Url::parse(HOME_URL).map_err(|_| "invalid url".to_string())?;
    content_webview(&app)?
        .navigate(url)
        .map_err(|_| "navigation failed".to_string())?;
    Ok(HOME_URL.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            navigate_to,
            go_back,
            go_forward,
            reload_page,
            go_home
        ])
        .setup(|app| {
            let window = WindowBuilder::new(app, "main")
                .title("Minimal")
                .inner_size(1280.0, 800.0)
                .min_inner_size(480.0, 320.0)
                .resizable(true)
                .build()?;

            window.add_child(
                WebviewBuilder::new("toolbar", WebviewUrl::App("index.html".into())),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(1280.0, TOOLBAR_HEIGHT),
            )?;

            let home_url = tauri::Url::parse(HOME_URL)?;
            let content_builder = WebviewBuilder::new("content", WebviewUrl::External(home_url))
                .initialization_script(COSMETIC_JS)
                .on_navigation(|url| is_allowed_content_navigation(url))
                .on_page_load(|webview, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        let _ =
                            webview.emit_to("toolbar", "url-changed", payload.url().to_string());
                    }
                });
            window.add_child(
                content_builder,
                LogicalPosition::new(0.0, TOOLBAR_HEIGHT),
                LogicalSize::new(1280.0, 800.0 - TOOLBAR_HEIGHT),
            )?;

            if let Some(content) = window.get_webview("content") {
                attach_ad_blocking(&content);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Resized(size) = event {
                let scale_factor = window.scale_factor().unwrap_or(1.0);
                let toolbar_h = (TOOLBAR_HEIGHT * scale_factor).round() as u32;
                let width = size.width;
                let height = size.height;
                if let Some(toolbar) = window.get_webview("toolbar") {
                    let _ = toolbar.set_size(PhysicalSize::new(width, toolbar_h));
                }
                if let Some(content) = window.get_webview("content") {
                    let _ = content.set_position(PhysicalPosition::new(0, toolbar_h as i32));
                    let _ = content
                        .set_size(PhysicalSize::new(width, height.saturating_sub(toolbar_h)));
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::{is_ad_host, is_allowed_content_navigation, normalize_url, BLOCKED_HOSTS};

    #[test]
    fn empty_is_error() {
        assert_eq!(normalize_url(""), Err("empty address".to_string()));
        assert_eq!(normalize_url("   "), Err("empty address".to_string()));
    }

    #[test]
    fn words_become_search() {
        assert_eq!(
            normalize_url("hello world").unwrap().to_string(),
            "https://www.google.com/search?q=hello%20world"
        );
    }

    #[test]
    fn bare_host_becomes_https() {
        assert_eq!(
            normalize_url("example.com").unwrap().to_string(),
            "https://example.com/"
        );
    }

    #[test]
    fn whitespace_beats_http_prefix() {
        assert_eq!(
            normalize_url("http://example.com/a b").unwrap().to_string(),
            "https://www.google.com/search?q=http%3A%2F%2Fexample.com%2Fa%20b"
        );
    }

    #[test]
    fn localhost_becomes_http() {
        assert_eq!(
            normalize_url("localhost:5173/x").unwrap().to_string(),
            "http://localhost:5173/x"
        );
    }

    #[test]
    fn javascript_scheme_is_rejected() {
        assert_eq!(
            normalize_url("javascript:alert(1)"),
            Err("unsupported scheme".to_string())
        );
    }

    #[test]
    fn ftp_scheme_is_rejected() {
        assert_eq!(
            normalize_url("ftp://x.com"),
            Err("unsupported scheme".to_string())
        );
    }

    #[test]
    fn non_ascii_search_is_percent_encoded() {
        assert_eq!(
            normalize_url("café menu").unwrap().to_string(),
            "https://www.google.com/search?q=caf%C3%A9%20menu"
        );
    }

    #[test]
    fn overlong_input_is_rejected() {
        let input = "a".repeat(8193);
        assert_eq!(normalize_url(&input), Err("invalid url".to_string()));
        // Exactly at the cap is still accepted (becomes a search).
        let at_cap = "a".repeat(8192);
        assert!(normalize_url(&at_cap).is_ok());
    }

    #[test]
    fn content_navigation_allows_http_https_about() {
        for raw in [
            "https://www.google.com/",
            "http://example.com/path",
            "about:blank",
        ] {
            let url = tauri::Url::parse(raw).unwrap();
            assert!(is_allowed_content_navigation(&url), "should allow {raw}");
        }
    }

    #[test]
    fn content_navigation_rejects_tauri_localhost() {
        let url = tauri::Url::parse("http://tauri.localhost/index.html").unwrap();
        assert!(!is_allowed_content_navigation(&url));
    }

    #[test]
    fn content_navigation_allows_local_start_page() {
        for raw in [
            "http://tauri.localhost/start.html",
            "tauri://localhost/start.html",
        ] {
            let url = tauri::Url::parse(raw).unwrap();
            assert!(is_allowed_content_navigation(&url), "should allow {raw}");
        }
    }

    #[test]
    fn content_navigation_rejects_https_tauri_localhost_start() {
        let url = tauri::Url::parse("https://tauri.localhost/start.html").unwrap();
        assert!(!is_allowed_content_navigation(&url));
    }

    #[test]
    fn content_navigation_rejects_other_schemes() {
        for raw in ["file:///etc/passwd", "javascript:alert(1)"] {
            let url = tauri::Url::parse(raw).unwrap();
            assert!(!is_allowed_content_navigation(&url), "should reject {raw}");
        }
    }

    #[test]
    fn ad_host_exact_match() {
        assert!(is_ad_host("doubleclick.net"));
        assert!(is_ad_host("googleadservices.com"));
        assert!(is_ad_host("ads.yahoo.com"));
    }

    #[test]
    fn ad_host_subdomain_match() {
        assert!(is_ad_host("sub.googlesyndication.com"));
        assert!(is_ad_host("pagead2.googlesyndication.com"));
        assert!(is_ad_host("a.b.criteo.com"));
    }

    #[test]
    fn ad_host_uppercase_direct() {
        assert!(is_ad_host("DOUBLECLICK.NET"));
        assert!(is_ad_host("PageAd2.GoogLeSyndication.COM"));
    }

    #[test]
    fn ad_host_suffix_tricks_do_not_match() {
        assert!(!is_ad_host("evilgoogleadservices.com"));
        assert!(!is_ad_host("googleadservices.com.evil.com"));
        assert!(!is_ad_host("notdoubleclick.net"));
        assert!(!is_ad_host("doubleclick.net.evil.com"));
    }

    #[test]
    fn ad_host_trusted_hosts_not_blocked() {
        assert!(!is_ad_host("www.google.com"));
        assert!(!is_ad_host("google.com"));
        assert!(!is_ad_host("youtube.com"));
        assert!(!is_ad_host("example.com"));
        assert!(!is_ad_host("tauri.localhost"));
    }

    #[test]
    fn blocked_hosts_list_has_26_entries() {
        assert_eq!(BLOCKED_HOSTS.len(), 26);
        assert!(BLOCKED_HOSTS.contains(&"doubleclick.net"));
        assert!(BLOCKED_HOSTS.contains(&"contextweb.com"));
    }

    #[test]
    fn content_navigation_blocks_ad_host() {
        for raw in [
            "https://www.doubleclick.net/",
            "https://doubleclick.net/",
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://googleadservices.com/pagead/aclk",
        ] {
            let url = tauri::Url::parse(raw).unwrap();
            assert!(!is_allowed_content_navigation(&url), "should block {raw}");
        }
    }

    #[test]
    fn content_navigation_allows_example_and_start_page() {
        for raw in [
            "https://example.com/",
            "http://example.com/path",
            "http://tauri.localhost/start.html",
            "tauri://localhost/start.html",
        ] {
            let url = tauri::Url::parse(raw).unwrap();
            assert!(is_allowed_content_navigation(&url), "should allow {raw}");
        }
    }

    #[test]
    fn ad_host_trailing_dot_blocked() {
        assert!(is_ad_host("doubleclick.net."));
        assert!(is_ad_host("sub.doubleclick.net."));
        assert!(is_ad_host("a.b.criteo.com."));
        // Only ONE trailing dot is stripped: a double dot still evades
        // (acceptable residual, documented in is_ad_host).
        assert!(!is_ad_host("doubleclick.net.."));
        // Trailing dot does not turn allowed hosts into blocked ones.
        assert!(!is_ad_host("google.com."));
        assert!(!is_ad_host("www.google.com."));
        assert!(!is_ad_host("evilgoogleadservices.com."));
        assert!(!is_ad_host("youtube.com."));
    }

    #[test]
    fn content_navigation_blocks_trailing_dot_ad_host() {
        let url = tauri::Url::parse("https://doubleclick.net./x").unwrap();
        assert!(!is_allowed_content_navigation(&url));
        let sub =
            tauri::Url::parse("https://pagead2.googlesyndication.com./pagead/js/adsbygoogle.js")
                .unwrap();
        assert!(!is_allowed_content_navigation(&sub));
    }
}
