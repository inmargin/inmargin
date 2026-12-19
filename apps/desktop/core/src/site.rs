//! Sites, as the excluded-sites list keeps them: a page's host only, never its address, in its ASCII form (an accented
//! host as punycode, "münchen.de" as "xn--mnchen-3ya.de"), which is how browsers give a page's address.

/// The site of a page address: its host, lowercase and in ASCII, without `www.`, a port or a login
/// ("https://www.Example.com:8443/a?b" is "example.com"). None for what isn't a web page (`about:blank`, `file:`,
/// `chrome://settings`) or a host that can't be one.
pub fn of(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? };
    let host = host.trim_end_matches('.');
    let host = if host.starts_with('[') {
        host.to_ascii_lowercase()
    } else {
        // UTS 46 lets a space or an underscore through; a host has neither.
        idna::domain_to_ascii(host).ok().filter(|h| h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))?
    };
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (!host.is_empty()).then(|| host.to_string())
}

/// What a person typed in the settings, as a site: "https://docs.google.com/x" or "Docs.Google.com" is
/// "docs.google.com".
pub fn typed(s: &str) -> Option<String> {
    let s = s.trim();
    if s.contains("://") { of(s) } else { of(&format!("https://{s}")) }.filter(|h| h.contains('.') || h == "localhost")
}

/// A site as people write it: "xn--mnchen-3ya.de" is "münchen.de".
pub fn shown(site: &str) -> String {
    match idna::domain_to_unicode(site) {
        (u, Ok(())) => u,
        _ => site.to_string(),
    }
}

/// The excluded site a host falls under, if any: the site itself and every subdomain of it ("google.com" covers
/// "docs.google.com"; "docs.google.com" doesn't cover "mail.google.com").
pub fn excluded<'a>(host: &str, sites: &'a [String]) -> Option<&'a str> {
    sites.iter().map(String::as_str).find(|s| host == *s || host.strip_suffix(*s).is_some_and(|p| p.ends_with('.')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_is_kept() {
        assert_eq!(of("https://www.Example.com:8443/a/b?c=d#e").as_deref(), Some("example.com"));
        assert_eq!(of("http://user:pw@mail.google.com/mail/u/0/").as_deref(), Some("mail.google.com"));
        assert_eq!(of("https://docs.google.com").as_deref(), Some("docs.google.com"));
        assert_eq!(of("https://[::1]:3000/").as_deref(), Some("[::1]"));
        assert_eq!(of("about:blank"), None);
        assert_eq!(of("chrome://settings"), None);
        assert_eq!(of("file:///Users/a/x.html"), None);
    }

    #[test]
    fn typed_sites() {
        assert_eq!(typed(" Docs.Google.com ").as_deref(), Some("docs.google.com"));
        assert_eq!(typed("https://www.linkedin.com/feed/").as_deref(), Some("linkedin.com"));
        assert_eq!(typed("localhost:5173").as_deref(), Some("localhost"));
        assert_eq!(typed("hello"), None);
        assert_eq!(typed(""), None);
    }

    // Browsers give an accented host as punycode (Chrome's AXURL / UIA value, Safari's NSURL): a site typed as people
    // write it ("München.de") must still match the page it names.
    #[test]
    fn an_accented_site_matches_its_page() {
        let page = of("https://www.xn--mnchen-3ya.de/stadt").unwrap();
        let sites = vec![typed("München.DE").unwrap()];
        assert_eq!(excluded(&page, &sites), Some(sites[0].as_str()));
    }

    #[test]
    fn an_accented_site_is_kept_in_ascii_and_shown_as_written() {
        assert_eq!(typed("München.DE").as_deref(), Some("xn--mnchen-3ya.de"));
        assert_eq!(typed("https://xn--mnchen-3ya.de/").as_deref(), Some("xn--mnchen-3ya.de"));
        assert_eq!(shown("xn--mnchen-3ya.de"), "münchen.de");
        assert_eq!(shown("docs.google.com"), "docs.google.com");
        assert_eq!(typed("bad host.com"), None);
    }

    #[test]
    fn subdomains_fall_under_their_site() {
        let sites = vec!["google.com".to_string(), "chat.openai.com".to_string()];
        assert_eq!(excluded("google.com", &sites), Some("google.com"));
        assert_eq!(excluded("docs.google.com", &sites), Some("google.com"));
        assert_eq!(excluded("chat.openai.com", &sites), Some("chat.openai.com"));
        assert_eq!(excluded("openai.com", &sites), None);
        assert_eq!(excluded("notgoogle.com", &sites), None);
        assert_eq!(excluded("google.com.evil.io", &sites), None);
    }
}
