//! Whether a login belongs to a page: the one rule, over the page's origin as the browser reports it and the hosts the
//! login is saved for.
//!
//! A login belongs to a page when one of its saved hosts **is** the page's host: the same name, compared whole, in the
//! form a browser compares them (lower case, internationalised names as punycode, an address in its one spelling). A
//! saved host that names a port matches that port only; one that names none matches any, since most vaults keep the
//! name alone. Nothing is a match by how it begins, ends or contains.
//!
//! A saved host of the same registered domain (`www.example.com` and `login.example.com`, by the public suffix list),
//! or the same host at another port, is **offered** as another host and needs the person's yes in the app. So does any
//! page over plain `http`, unless the login is saved for `http://` there.

use alloc::borrow::ToOwned;
use alloc::string::{String, ToString};
use core::fmt;

use url::{Host, Url};

/// A page's origin: its scheme, its host and its port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    secure: bool,
    host: Host<String>,
    port: u16,
}

impl Site {
    /// The site of a page's address; `None` for anything that is not a web page (`http` or `https` with a host).
    #[must_use]
    pub fn parse(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let secure = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        Some(Self {
            secure,
            host: url.host()?.to_owned(),
            port: url.port_or_known_default()?,
        })
    }

    /// Whether the page came over `https`.
    #[must_use]
    pub const fn is_secure(&self) -> bool {
        self.secure
    }

    pub(crate) fn host(&self) -> String {
        self.host.to_string()
    }

    pub(crate) fn saved_host(&self) -> String {
        let usual = if self.secure { 443 } else { 80 };
        if self.port == usual {
            self.host()
        } else {
            alloc::format!("{}:{}", self.host, self.port)
        }
    }
}

impl fmt::Display for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (scheme, usual) = if self.secure {
            ("https", 443)
        } else {
            ("http", 80)
        };
        write!(f, "{scheme}://{}", self.host)?;
        if self.port != usual {
            write!(f, ":{}", self.port)?;
        }
        Ok(())
    }
}

/// A host a login is saved for: a name or an address, perhaps with a port, perhaps as a whole address.
struct Saved {
    plain: bool,
    host: Host<String>,
    port: Option<u16>,
}

impl Saved {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (plain, url, port) = if text.contains("://") {
            let url = Url::parse(text).ok()?;
            let plain = match url.scheme() {
                "https" => false,
                "http" => true,
                _ => return None,
            };
            let port = url.port();
            (plain, url, port)
        } else if text.parse::<core::net::Ipv6Addr>().is_ok() {
            (
                false,
                Url::parse(&alloc::format!("https://[{text}]/")).ok()?,
                None,
            )
        } else {
            // A bare host can explicitly name either scheme's default port.
            let url = Url::parse(&alloc::format!("http://{text}")).ok()?;
            let port = url
                .port()
                .or_else(|| Url::parse(&alloc::format!("https://{text}")).ok()?.port());
            (false, url, port)
        };
        Some(Self {
            plain,
            host: url.host()?.to_owned(),
            port,
        })
    }
}

/// What the rule says of a login and a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    /// How it matches; `None` for a login that has nothing to do with the page.
    pub fit: Option<Fit>,
    /// Whether the page is plain `http` and the login is not saved for that.
    pub exposed: bool,
}

/// How a login matches a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fit {
    /// It is saved for this host.
    Here,
    /// It is saved for this other host (as saved) of the same registered domain, or for another port of this host.
    Elsewhere(String),
}

impl Judged {
    /// Whether the person must say yes in the app before the login is given to the page.
    #[must_use]
    pub fn asks(&self) -> bool {
        self.exposed || self.fit != Some(Fit::Here)
    }
}

/// Judges a login's saved hosts against a page. The best of them counts.
#[must_use]
pub fn judge<'a>(site: &Site, hosts: impl IntoIterator<Item = &'a str>) -> Judged {
    let mut elsewhere = None;
    let mut here = false;
    let mut plain = false;
    for text in hosts {
        let Some(saved) = Saved::parse(text) else {
            continue;
        };
        if saved.host == site.host {
            if saved.port.is_none_or(|port| port == site.port) {
                here = true;
                plain |= saved.plain;
            } else if elsewhere.is_none() {
                elsewhere = Some(text.trim().to_owned());
            }
        } else if elsewhere.is_none()
            && registered(&site.host)
                .zip(registered(&saved.host))
                .is_some_and(|(page, saved)| page == saved)
        {
            elsewhere = Some(text.trim().to_owned());
        }
    }
    Judged {
        fit: if here {
            Some(Fit::Here)
        } else {
            elsewhere.map(Fit::Elsewhere)
        },
        exposed: !site.secure && !plain,
    }
}

/// The registered domain of a name under a suffix the public list knows. None for an address, for a suffix itself and
/// for a name under one it does not know (`.lan`, `.internal`), where nobody can say who shares it.
fn registered(host: &Host<String>) -> Option<&str> {
    let Host::Domain(name) = host else {
        return None;
    };
    let domain = psl::domain(name.as_bytes())?;
    if !domain.suffix().is_known() {
        return None;
    }
    core::str::from_utf8(domain.as_bytes()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(page: &str, saved: &str) -> Option<Fit> {
        judge(&Site::parse(page).expect("a web page"), [saved]).fit
    }

    fn elsewhere(saved: &str) -> Option<Fit> {
        Some(Fit::Elsewhere(saved.to_owned()))
    }

    #[test]
    fn the_same_host_matches_in_any_spelling_a_browser_reads_as_it() {
        for (page, saved) in [
            ("https://example.com/", "example.com"),
            ("https://EXAMPLE.com/login?next=/", "Example.COM"),
            ("https://example.com/", " example.com "),
            ("https://example.com/", "https://example.com/account"),
            ("https://example.com:8443/", "example.com"),
            ("https://example.com:8443/", "example.com:8443"),
            ("https://example.com/", "example.com:443"),
            ("https://b\u{fc}cher.example/", "xn--bcher-kva.example"),
            ("https://xn--bcher-kva.example/", "B\u{dc}CHER.example"),
            ("https://192.0.2.7/", "192.0.2.7"),
            ("https://[2001:db8::7]/", "2001:db8:0:0::7"),
            ("https://[2001:db8::7]:8443/", "[2001:db8::7]:8443"),
            ("https://nas/", "nas"),
        ] {
            assert_eq!(fit(page, saved), Some(Fit::Here), "{page} for {saved}");
        }
    }

    #[test]
    fn a_near_miss_is_no_match_at_all() {
        for (page, saved) in [
            ("https://example.com.evil.test/", "example.com"),
            ("https://notexample.com/", "example.com"),
            ("https://example.com/", "notexample.com"),
            ("https://example.co/", "example.com"),
            ("https://example.org/", "example.com"),
            ("https://example.com@evil.test/", "example.com"),
            ("https://evil.test/example.com", "example.com"),
            ("https://evil.test/?https://example.com/", "example.com"),
            // A Cyrillic letter that looks like the Latin one.
            ("https://ex\u{430}mple.com/", "example.com"),
            ("https://192.0.2.70/", "192.0.2.7"),
            ("https://1.192.0.2.7.evil.test/", "192.0.2.7"),
            ("https://192.0.2.7/", "192.0.2.8"),
            // Each is a customer of the suffix, not of one owner.
            ("https://bob.github.io/", "alice.github.io"),
            ("https://bob.co.uk/", "alice.co.uk"),
            // Nobody can say who shares a suffix the list does not know.
            ("https://printer.office.lan/", "router.office.lan"),
            ("https://example.com/", ""),
            ("https://example.com/", "not a host"),
            ("https://example.com/", "androidapp://example.com"),
        ] {
            assert_eq!(fit(page, saved), None, "{page} for {saved:?}");
        }
    }

    #[test]
    fn another_host_of_the_registered_domain_is_only_an_offer() {
        for (page, saved) in [
            ("https://login.example.com/", "example.com"),
            ("https://example.com/", "www.example.com"),
            // A pattern is a host like any other here: it never makes an exact match.
            ("https://a.example.com/", "*.example.com"),
            ("https://a.example.co.uk/", "b.example.co.uk"),
            ("https://example.com:8443/", "example.com:9443"),
            ("https://example.com/", "example.com:80"),
            ("https://192.0.2.7:4443/", "192.0.2.7:9443"),
        ] {
            let judged = judge(&Site::parse(page).expect("a web page"), [saved]);
            assert_eq!(judged.fit, elsewhere(saved), "{page} for {saved}");
            assert!(judged.asks(), "{page} for {saved}");
        }
    }

    #[test]
    fn the_best_saved_host_counts() {
        let site = Site::parse("https://login.example.com/").expect("a web page");
        let judged = judge(&site, ["example.com", "login.example.com"]);
        assert_eq!(judged.fit, Some(Fit::Here));
        assert!(!judged.asks());
    }

    #[test]
    fn a_plain_page_asks_unless_the_login_is_saved_for_one() {
        let site = Site::parse("http://example.com/").expect("a web page");
        for saved in ["example.com", "https://example.com"] {
            let judged = judge(&site, [saved]);
            assert_eq!(judged.fit, Some(Fit::Here));
            assert!(judged.exposed && judged.asks(), "{saved}");
        }
        assert!(!judge(&site, ["http://example.com"]).asks());
        // Saved for `http` on another host says nothing about this one.
        assert!(judge(&site, ["example.com", "http://www.example.com"]).asks());
        // And a login saved for `http` is given to the same host over `https`.
        let secure = Site::parse("https://example.com/").expect("a web page");
        assert!(!judge(&secure, ["http://example.com"]).asks());
    }

    #[test]
    fn only_a_web_page_is_a_site() {
        for address in [
            "",
            "example.com",
            "about:blank",
            "chrome://settings/",
            "file:///etc/passwd",
            "data:text/html,x",
            "javascript:alert(1)",
            "https://",
            "blob:https://example.com/x",
        ] {
            assert_eq!(Site::parse(address), None, "{address:?}");
        }
        let shown =
            |address: &str| alloc::string::ToString::to_string(&Site::parse(address).unwrap());
        assert_eq!(
            shown("https://Example.com:443/a?b#c"),
            "https://example.com"
        );
        assert_eq!(shown("http://example.com:8080/"), "http://example.com:8080");
    }
}
