//! The public YC homepage ships both server-rendered content and paired image records.
//! Use its first-party values, never evaluate React props as markup or script.
use super::{Document, PageStyles, html::decode};
use url::Url;
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub struct Gallery {
    pub names: Vec<String>,
}
fn clean(s: &str) -> String {
    decode(s.split('<').next().unwrap_or("").trim())
        .chars()
        .take(320)
        .collect()
}
pub fn page(url: &Url, s: &str, width: i32) -> Option<Document> {
    if url.origin().ascii_serialization() != "https://www.ycombinator.com" || url.path() != "/" {
        return None;
    }
    let raw = s.split_once("data-page=\"")?.1.split_once('"')?.0;
    if raw.len() > 192 * 1024 {
        return None;
    }
    let data: serde_json::Value = serde_json::from_str(&decode(raw)).ok()?;
    if data["component"] != "NewHomePage" {
        return None;
    }
    let (top, hero) = s.split_once("<span>YC turns ")?;
    let title = format!("YC turns {}", clean(hero));
    let line = hero.split_once("<br/>")?.1.split_once("<span>")?.1;
    let row2 = clean(line);
    let emphasis = clean(line.split_once("<span class=\"italic\">")?.1);
    let (q, cite) = hero.rsplit_once("<cite ")?;
    let quote = clean(&format!(
        "[1] {}",
        q.rsplit_once("[1]</span>")?.1.replace("<!-- -->", "")
    ));
    let author = clean(cite.split_once('>')?.1);
    if title.is_empty() || emphasis.is_empty() || quote.is_empty() {
        return None;
    }
    let mut html = String::from("<body><div class=nav>");
    for (href, label) in [
        ("/about", "About"),
        ("/companies", "Companies"),
        ("/library", "Library"),
        ("/", "Y"),
        ("/partners", "Partners"),
        ("/jobs", "Startup Jobs"),
        ("/apply", "Apply"),
    ] {
        if !top.contains(&format!("href=\"{href}\"")) {
            continue;
        }
        let class = match label {
            "Y" => "logo",
            "Apply" => "apply",
            _ => "navlink",
        };
        html.push_str(&format!(
            "<div class={class}><a href='{href}'>{label}</a></div>"
        ));
    }
    html.push_str(&format!("</div><div class=opening><div class=lead>{}</div><div class=lead>{} <em>{}</em><a href='#note' class=note>[1]</a></div><div id=note class=quote>{}</div><div class=credit>{}</div></div><div class=arrow><a href='#companies'>⌄</a></div><div id=companies>",escape(&title),escape(&row2),escape(&emphasis),escape(&quote),escape(&author)));
    let mut names = vec![];
    for item in data["props"]["companies"].as_array()?.iter().take(24) {
        if item["isTextOnly"] == true {
            if let (Some(value), Some(sub)) = (item["name"].as_str(), item["subtitle"].as_str()) {
                html.push_str(&format!(
                    "<div class=lead>{}</div><div class=label>{}</div>",
                    escape(value),
                    escape(sub)
                ));
            }
            continue;
        }
        let name = item["name"].as_str()?;
        if name.len() > 64 {
            continue;
        }
        let mut parts = [String::new(), String::new()];
        for (index, (key, label)) in [("young", "During YC"), ("now", "Now")]
            .into_iter()
            .enumerate()
        {
            let src = item["images"][index].as_str()?;
            let u = Url::parse(src).ok()?;
            if u.scheme() != "https"
                || u.domain() != Some("bookface-static.ycombinator.com")
                || !u.path().starts_with("/assets/ycdc/beforevsnow/")
                || src.len() > 1024
            {
                return None;
            }
            let caption = item["descriptions"][key].as_str()?;
            parts[index] = format!(
                "<div class=side><div class=label>{label}</div><img src=\"{}\" alt=\"{}\" width=800 height=800><div class=caption>{}</div></div>",
                escape(src),
                escape(name),
                escape(&caption.chars().take(220).collect::<String>())
            );
        }
        html.push_str(&format!(
            "<div class=pair>{}<div style='min-height:1px'></div>{}</div>",
            parts[0], parts[1]
        ));
        names.push(name.to_owned());
    }
    if names.is_empty() {
        return None;
    }
    html.push_str("</div>");
    // Preserve the site's article, images, video links and footer below the gallery.
    if let Some((_, rest)) = s.rsplit_once(">In 2005, Y Combinator") {
        html.push_str("<div class=story><p>In 2005, Y Combinator");
        html.push_str(rest);
    }
    let css = include_str!("showcase.css");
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
    if d.pictures.len() < names.len() * 2 {
        return None;
    }
    d.title = "Y Combinator".into();
    d.showcase = Some(Box::new(Gallery { names }));
    Some(d)
}
