use url::Url;

pub fn canon(mut u: Url) -> Option<Url> {
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    u.set_fragment(None);
    if u.path().ends_with("/index.html") {
        let dir = u.path().trim_end_matches("index.html").to_string();
        u.set_path(&dir);
    }
    Some(u)
}

pub fn normalize(page: &Url, href: &str, base: &str) -> Option<Url> {
    let u = canon(page.join(href.trim()).ok()?)?;
    if u.as_str().starts_with(base) {
        Some(u)
    } else {
        None
    }
}

pub fn ext_of(u: &Url) -> String {
    let last = u.path().rsplit('/').next().unwrap_or("");
    match last.rsplit_once('.') {
        Some((_, e)) if !e.is_empty() => e.to_lowercase(),
        _ => "html".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn extensions() {
        assert_eq!(ext_of(&u("http://h/a/b.JPEG")), "jpeg");
        assert_eq!(ext_of(&u("http://h/api/")), "html");
        assert_eq!(ext_of(&u("http://h/docs/intro")), "html");
        assert_eq!(ext_of(&u("http://h/v1.2/readme")), "html");
        assert_eq!(ext_of(&u("http://h/")), "html");
    }

    #[test]
    fn canonical_urls() {
        let c = |s: &str| canon(u(s)).unwrap().to_string();
        assert_eq!(c("http://h/a.html#x"), "http://h/a.html");
        assert_eq!(c("http://h/index.html"), "http://h/");
        assert_eq!(c("http://h/docs/index.html"), "http://h/docs/");
        assert_eq!(c("http://h/myindex.html"), "http://h/myindex.html");
        assert!(canon(u("mailto:x@y.z")).is_none());
    }
}
