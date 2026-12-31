//! DuckDuckGo Lite's public GET search, without enabling arbitrary POST forms.
use super::{
    Document, PageStyles,
    html::{attrs, decode},
};
use url::Url;
const HOME: &str = "https://lite.duckduckgo.com/lite/";
pub struct Filters {
    pub options: [Vec<(String, String)>; 2],
    pub selected: [usize; 2],
    pub next: Option<String>,
}
impl Filters {
    pub fn target(&self, query: &str, offset: Option<usize>) -> String {
        let mut url = Url::parse(HOME).unwrap();
        url.query_pairs_mut().append_pair("q", query.trim());
        for (i, k) in ["kl", "df"].iter().enumerate() {
            let v = &self.options[i][self.selected[i]].0;
            if !v.is_empty() {
                url.query_pairs_mut().append_pair(k, v);
            }
        }
        if let Some(n) = offset {
            url.query_pairs_mut()
                .append_pair("s", &n.to_string())
                .append_pair("dc", &(n + 1).to_string());
        }
        url.into()
    }
}
fn options(html: &str, name: &str) -> Option<Vec<(String, String)>> {
    let s = html
        .split_once(&format!("name=\"{name}\""))?
        .1
        .split_once("</select>")?
        .0;
    let pairs: Vec<_> = s
        .split("<option ")
        .skip(1)
        .take(100)
        .filter_map(|x| {
            let (attr, text) = x.split_once('>')?;
            let v = attrs(attr).value;
            let label = decode(text.split_once('<')?.0.trim());
            (v.len() < 18
                && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                && label.len() < 120
                && !label.contains('\0'))
            .then(|| (v.to_owned(), label.into_owned()))
        })
        .collect();
    (!pairs.is_empty()).then_some(pairs)
}
pub fn page(url: &Url, s: &str, width: i32) -> Option<Document> {
    if !url.as_str().starts_with(HOME) || url.path() != "/lite/" {
        return None;
    }
    let (form, results) = s.split_once("</form>")?;
    let get = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
            .unwrap_or_default()
    };
    let q = get("q");
    if q.is_empty() || !form.contains("class='query'") {
        return None;
    }
    let mut filters = Filters {
        options: [options(form, "kl")?, options(form, "df")?],
        selected: [0, 0],
        next: None,
    };
    for (i, k) in ["kl", "df"].into_iter().enumerate() {
        let current = get(k);
        filters.selected[i] = filters.options[i]
            .iter()
            .position(|v| v.0 == current)
            .unwrap_or(0);
    }
    if let Some(next) = results
        .split("<form class=\"next_form\"")
        .nth(1)
        .and_then(|x| x.split_once("</form>"))
    {
        let n = next
            .0
            .split("<input ")
            .skip(1)
            .filter_map(|x| x.split_once('>'))
            .map(|(x, _)| attrs(x))
            .find(|a| a.name == "s")
            .and_then(|a| a.value.parse::<usize>().ok());
        if let Some(n @ 1..=10000) = n {
            filters.next = Some(filters.target(&q, Some(n)));
        }
    }
    let html = format!(
        "<body><div class=header>DuckDuckGo</div><div class=bar><form action=/lite/><input name=q type=text></form></div>{results}"
    );
    let css = "body{background:#191919;color:#efefef;font:15px Arial;padding:20px 28px} .header{font-size:32px;font-weight:bold;color:#ff6534;margin-bottom:16px}.bar{max-width:690px;margin-bottom:10px} .extra,.next_form,select{display:none} a{color:#8bc5fa;text-decoration:underline} .result-link{font-size:18px;text-decoration:none} .link-text{font-size:13px;color:#87c9bb} .result-snippet{font-size:15px;line-height:1.45} table{margin-top:10px;width:100%} td{padding:1px 2px 1px 0}";
    let mut d = Document::web(
        &html,
        &[],
        &PageStyles {
            width,
            sheets: vec![css.into()],
            vector: false,
            cosmetic: None,
        },
    );
    d.form.as_mut()?.action = HOME.into();
    d.title = format!("{q} at DuckDuckGo");
    d.filters = Some(Box::new(filters));
    Some(d)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_query_and_filters_only() {
        let url = Url::parse("https://lite.duckduckgo.com/lite/?q=hi&kl=de-de").unwrap();
        let s = r#"<form method=post><input class='query'><select name="kl"><option value="">All</option><option value="de-de">Germany</option></select><select name="df"><option value="">Any</option></select></form><form class="next_form"><input name="s" value="30"><input name="token" value="ignored"></form>"#;
        let d = page(&url, s, 1000).unwrap();
        let f = d.filters.unwrap();
        assert_eq!(
            f.next.unwrap(),
            "https://lite.duckduckgo.com/lite/?q=hi&kl=de-de&s=30&dc=31"
        );
        assert!(
            page(
                &Url::parse("https://other.test/lite/?q=hi").unwrap(),
                s,
                900
            )
            .is_none()
        );
    }
}
