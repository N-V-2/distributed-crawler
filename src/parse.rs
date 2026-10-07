use crate::url_rules::normalize;
use scraper::node::Node;
use scraper::{Html, Selector};
use std::collections::BTreeSet;
use url::Url;

pub fn parse_html(body: &str, page: &Url, base: &str) -> (u64, Vec<String>) {
    let document = Html::parse_document(body);
    let selector =
        Selector::parse("a[href], link[href], img[src], script[src], iframe[src], source[src]")
            .unwrap();
    let mut links = BTreeSet::new(); // sorted + unique => deterministic
    for element in document.select(&selector) {
        let raw = element
            .value()
            .attr("href")
            .or_else(|| element.value().attr("src"));
        if let Some(href) = raw {
            if let Some(absolute) = normalize(page, href, base) {
                links.insert(absolute.to_string());
            }
        }
    }
    let words = count_words(&document);
    (words, links.into_iter().collect())
}

pub fn count_words(doc: &Html) -> u64 {
    let mut words = 0;
    for node in doc.tree.nodes() {
        if let Node::Text(t) = node.value() {
            let in_code = node.ancestors().any(|a| {
                matches!(a.value(), Node::Element(e)
                    if matches!(e.name(), "script" | "style" | "template"))
            });
            if in_code {
                continue;
            }
            let s: &str = &t.text;
            for w in s.split_whitespace() {
                if w.to_lowercase()
                    .starts_with(|c: char| c.is_ascii_lowercase())
                {
                    words += 1;
                }
            }
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }
    #[test]
    fn words_and_links() {
        let html = r#"<html><head><title>Ant farm</title><style>body{}</style></head>
            <body><!-- hidden words here --><p class="x y">Ant 42 ant, 9lives <a href="b.html#top">B</a></p>
            <img src="img/Pic.JPG"><a href="https://other.org/x">out</a><a href="../up.html">up</a>
            <a href="index.html">home</a>
            <script>var notaword = 1;</script></body></html>"#;
        let (words, links) = parse_html(html, &u("http://h/docs/a.html"), "http://h/docs/");
        // ant farm | ant ant, | B | out | up | home
        // (42, 9lives, the comment, <style> and <script> are not counted)
        assert_eq!(words, 8);
        assert_eq!(
            links,
            vec![
                "http://h/docs/".to_string(),
                "http://h/docs/b.html".to_string(),
                "http://h/docs/img/Pic.JPG".to_string(),
            ]
        );
    }
}
