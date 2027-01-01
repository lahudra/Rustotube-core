//! Lightweight, read-only view of the public HTML response. Never evaluate player code.
pub mod comments;
use super::{
    BOLD, Document, Font, Item, Picture, Style,
    html::{Token, Tokens, decode},
    picture::Card,
};
use serde_json::Value;
use url::Url;
pub const BG: u32 = 0x0f0f0f;
const INK: u32 = 0xf1f1f1;

pub const TOPICS: [&str; 6] = [
    "Игры",
    "Спорт",
    "Технологии",
    "Путешествия",
    "Новости",
    "Наука",
];

pub fn topics(en: bool) -> [&'static str; 6] {
    if en {
        [
            "Gaming",
            "Sports",
            "Technology",
            "Travel",
            "News",
            "Science",
        ]
    } else {
        TOPICS
    }
}
pub fn search(query: &str) -> String {
    let mut url = Url::parse("https://www.youtube.com/results").unwrap();
    url.query_pairs_mut().append_pair("search_query", query);
    url.into()
}
pub(crate) fn valid(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
fn short(s: &str, n: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(n).collect()
}
fn text(o: &Value) -> String {
    if let Some(s) = o["content"].as_str().or_else(|| o["simpleText"].as_str()) {
        return short(s, 140);
    }
    o["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .take(12)
        .filter_map(|r| r["text"].as_str())
        .flat_map(str::chars)
        .filter(|c| !c.is_control())
        .take(140)
        .collect()
}
// Parse just a renderer, not the multi-megabyte application state.
fn object(raw: &str) -> Option<Value> {
    let raw = raw.trim_start().strip_prefix(':')?.trim_start();
    if !raw.starts_with('{') {
        return None;
    }
    serde_json::Deserializer::from_slice(&raw.as_bytes()[..raw.len().min(64 * 1024)])
        .into_iter()
        .next()?
        .ok()
}
fn style(px: u8, flags: u8, fg: u32) -> Style {
    Style {
        font: Font { px, flags },
        fg,
        bg: BG,
        ..Style::default()
    }
}
fn label(d: &mut Document, s: &str, px: u8, bold: bool, color: u32, gap: u8) {
    d.span(s, style(px, if bold { BOLD } else { 0 }, color));
    d.line(gap);
}
fn thumbnail(o: &Value, id: &str) -> String {
    let sources = o["thumbnail"]["thumbnails"]
        .as_array()
        .or_else(|| o["contentImage"]["thumbnailViewModel"]["image"]["sources"].as_array());
    let prefix = format!("https://i.ytimg.com/vi/{id}/");
    sources
        .into_iter()
        .flatten()
        .take(20)
        .filter_map(|v| {
            let w = v["width"].as_u64()?;
            let src = v["url"].as_str()?;
            let name = src.strip_prefix(&prefix)?.split('?').next()?;
            ((480..=1280).contains(&w)
                && src.len() <= 2048
                && matches!(
                    name,
                    "hqdefault.jpg" | "sddefault.jpg" | "hq720.jpg" | "maxresdefault.jpg"
                ))
            .then_some((w, src))
        })
        .max_by_key(|v| v.0)
        .map_or_else(|| format!("{prefix}hqdefault.jpg"), |(_, s)| s.to_owned())
}
fn record(o: &Value) -> Option<(String, Picture)> {
    // A reel must keep its feed destination. Never copy navigation URLs or
    // untrusted thumbnail hosts from the page into a privileged profile.
    let reel = &o["onTap"]["innertubeCommand"]["reelWatchEndpoint"];
    let legacy = &o["navigationEndpoint"]["reelWatchEndpoint"];
    if let Some(id) = reel["videoId"]
        .as_str()
        .or_else(|| legacy["videoId"].as_str())
    {
        if !valid(id) {
            return None;
        }
        let title = [
            &o["overlayMetadata"]["primaryText"],
            &o["headline"],
            &o["title"],
        ]
        .into_iter()
        .map(text)
        .find(|s| !s.is_empty())?;
        return Some((
            format!("/shorts/{id}"),
            Picture {
                key: 0,
                src: thumbnail(o, id),
                width: 640,
                height: 360,
                alt: title,
                encoded: None,
                card: Some(Card {
                    byline: text(&o["overlayMetadata"]["secondRow"]),
                    duration: "Shorts".into(),
                }),
            },
        ));
    }
    let (id, title, byline, duration) = if let Some(id) = o["videoId"].as_str() {
        (
            id,
            text(&o["title"]),
            text(&o["longBylineText"]),
            text(&o["lengthText"]),
        )
    } else {
        if o["contentType"] != "LOCKUP_CONTENT_TYPE_VIDEO" {
            return None;
        }
        let m = &o["metadata"]["lockupMetadataViewModel"];
        (o["contentId"].as_str()?,text(&m["title"]),text(&m["metadata"]["contentMetadataViewModel"]["metadataRows"][0]["metadataParts"][0]["text"]),short(o["contentImage"]["thumbnailViewModel"]["overlays"][0]["thumbnailBottomOverlayViewModel"]["badges"][0]["thumbnailBadgeViewModel"]["text"].as_str().unwrap_or(""),12))
    };
    if title.is_empty() || !valid(id) {
        return None;
    }
    Some((
        format!("/watch?v={id}"),
        Picture {
            key: 0,
            src: thumbnail(o, id),
            width: 640,
            height: 360,
            alt: title,
            encoded: None,
            card: Some(Card { byline, duration }),
        },
    ))
}
fn cards(source: &str) -> Vec<(String, Picture)> {
    let mut out = Vec::new();
    let mut attempts = 0;
    for t in Tokens(source) {
        let Token::Raw("script", _, raw) = t else {
            continue;
        };
        if !raw.contains("ytInitialData") {
            continue;
        }
        for (i, _) in raw.match_indices('"') {
            let tail = &raw[i..];
            if let Some(v) = tail
                .strip_prefix("\"videoRenderer\"")
                .or_else(|| tail.strip_prefix("\"gridVideoRenderer\""))
                .or_else(|| tail.strip_prefix("\"compactVideoRenderer\""))
                .or_else(|| tail.strip_prefix("\"playlistPanelVideoRenderer\""))
                .or_else(|| tail.strip_prefix("\"shortsLockupViewModel\""))
                .or_else(|| tail.strip_prefix("\"reelItemRenderer\""))
                .or_else(|| tail.strip_prefix("\"lockupViewModel\""))
            {
                attempts += 1;
                if let Some((href, card)) = object(v).as_ref().and_then(record)
                    && !out.iter().any(|(h, _)| h == &href)
                {
                    out.push((href, card));
                }
                if attempts >= 64 || out.len() >= 30 {
                    return out;
                }
            }
        }
    }
    out
}
fn watch(d: &mut Document, source: &str, id: &str) {
    let en = d.youtube_en;
    let details = source
        .split_once("\"videoDetails\"")
        .and_then(|(_, s)| object(s))
        .filter(|o| o["videoId"] == id)
        .unwrap_or_default();
    let title = details["title"]
        .as_str()
        .map(|s| short(s, 150))
        .or_else(|| {
            Tokens(source).find_map(|t| match t {
                Token::Raw("title", _, s) => {
                    Some(short(&decode(s.trim_end_matches(" - YouTube")), 150))
                }
                _ => None,
            })
        })
        .unwrap_or_else(|| (if en { "Video" } else { "Видео" }).into());
    d.title = format!("{title} · YouTube");
    let allowed = source
        .split_once("\"playabilityStatus\"")
        .and_then(|(_, s)| object(s))
        .is_some_and(|o| o["status"] == "OK")
        && details["videoId"] == id;
    let mut poster = style(16, 0, INK);
    if allowed {
        d.links
            .push(format!("https://www.youtube.com/watch?v={id}"));
        poster.link = 2;
    }
    let poster_url = details["thumbnail"]["thumbnails"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pic| {
            let width = pic["width"].as_u64()?;
            let url = pic["url"].as_str()?;
            (width <= 1280 && url.starts_with(&format!("https://i.ytimg.com/vi/{id}/")))
                .then_some((width, url))
        })
        .max_by_key(|p| p.0)
        .map_or_else(
            || format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            |(_, src)| src.to_owned(),
        );
    d.push_image(
        Picture {
            key: 0,
            src: poster_url,
            width: 1280,
            height: 720,
            alt: title.clone(),
            encoded: None,
            card: None,
        },
        poster,
    );
    d.line(12);
    label(d, &title, 22, true, INK, 6);
    if !allowed {
        label(
            d,
            if en {
                "Sign in or complete verification on YouTube to watch this video."
            } else {
                "Видео недоступно без входа или проверки YouTube."
            },
            16,
            false,
            0xffab9d,
            10,
        );
    }
    if let Some(author) = details["author"].as_str() {
        if let Some(channel) = details["channelId"].as_str().filter(|s| {
            s.len() == 24
                && s.starts_with("UC")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        }) {
            d.channel = Some((short(author, 64), format!("/channel/{channel}")));
        }
        let views = details["viewCount"]
            .as_str()
            .and_then(|v| v.parse::<u64>().ok())
            .map(|n| {
                if en {
                    format!("   ·   {n} views")
                } else if n >= 1000000 {
                    format!("   ·   {:.1} млн просмотров", n as f64 / 1e6)
                } else {
                    format!("   ·   {n} просмотров")
                }
            })
            .unwrap_or_default();
        label(
            d,
            &format!("{}{}", short(author, 100), views),
            16,
            true,
            INK,
            15,
        );
    }
    if let Some(description) = details["shortDescription"].as_str() {
        label(
            d,
            &description.chars().take(360).collect::<String>(),
            15,
            false,
            INK,
            18,
        );
    }
}
pub fn page(url: &Url, source: &str, status: &str) -> Option<Document> {
    if !matches!(
        url.domain()?,
        "www.youtube.com" | "youtube.com" | "m.youtube.com"
    ) {
        return None;
    }
    let path = url.path();
    let en = url.query_pairs().any(|(k, v)| k == "hl" && v == "en");
    let id = if path == "/watch" {
        url.query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
    } else {
        path.strip_prefix("/shorts/").map(String::from)
    }
    .filter(|id| valid(id));
    if id.is_none()
        && !matches!(path, "/" | "/results" | "/shorts" | "/playlist")
        && !["/@", "/channel/", "/feed/"]
            .iter()
            .any(|s| path.starts_with(s))
    {
        return None;
    }
    let query = url
        .query_pairs()
        .find(|(k, _)| k == "search_query")
        .map(|(_, v)| short(&v, 140))
        .unwrap_or_default();
    let mut d = Document::new();
    d.title = if query.is_empty() {
        "YouTube".to_string()
    } else {
        format!("{query} · YouTube")
    };
    d.youtube_en = en;
    d.background = BG;
    d.video_search = Some(query);
    d.links.push(String::new());
    d.items.push(Item::Search {
        pos: 0,
        style: Style {
            link: 1,
            ..Style::default()
        },
    });
    d.line(24);
    if status != "200" {
        d.title = format!("HTTP {status} · YouTube");
        label(
            &mut d,
            &format!("YouTube · HTTP {status}"),
            23,
            true,
            INK,
            6,
        );
        label(
            &mut d,
            if status == "429" {
                if en {
                    "Too many requests. Try again later."
                } else {
                    "Слишком много запросов. Повторите попытку позже."
                }
            } else {
                if en {
                    "Page unavailable. Try again later."
                } else {
                    "Сервис не вернул страницу. Попробуйте позже."
                }
            },
            16,
            false,
            INK,
            16,
        );
        return Some(d);
    }
    if let Some(id) = &id {
        watch(&mut d, source, id);
        if d.links.len() == 1 {
            d.links.push(String::new());
        } // reserve video action 2 for playable posters only
        comments::mount(&mut d, source, id, en);
    }
    let items = cards(source);
    if items.is_empty()
        && matches!(
            path,
            "/feed/playlists" | "/feed/subscriptions" | "/feed/you" | "/playlist"
        )
    {
        label(
            &mut d,
            if en {
                "Guest mode"
            } else {
                "Гостевой режим"
            },
            22,
            true,
            INK,
            10,
        );
        label(
            &mut d,
            if en {
                "Guest subscriptions and saved videos are kept until you close the window."
            } else {
                "Библиотека аккаунта недоступна. Подписки и сохранённые видео в панели слева хранятся только до закрытия окна."
            },
            16,
            false,
            0xbbbbbb,
            10,
        );
        return Some(d);
    }
    if path == "/" {
        for (i, topic) in topics(en).iter().enumerate() {
            d.links.push(search(topic));
            d.items.push(Item::Topic {
                pos: d.text.len() as u32,
                topic: i as u8,
                style: Style {
                    link: d.links.len() as u16,
                    ..Style::default()
                },
            });
            d.text.extend(topic.encode_utf16());
            d.text.push(10);
        }
    }
    if !items.is_empty() {
        if id.is_none() && path != "/" {
            label(
                &mut d,
                if path == "/results" {
                    if en {
                        "Search results"
                    } else {
                        "Результаты поиска"
                    }
                } else {
                    if en { "Videos" } else { "Видео" }
                },
                21,
                true,
                INK,
                18,
            );
        }
        for (href, picture) in items {
            d.links.push(href);
            let st = Style {
                bg: BG,
                link: d.links.len() as u16,
                ..Style::default()
            };
            d.push_image(picture, st);
        }
    } else if id.is_none() && path != "/" {
        label(
            &mut d,
            if en {
                "No results. Try another search."
            } else {
                "Нет доступных результатов. Попробуйте другой запрос."
            },
            18,
            false,
            0xbbbbbb,
            15,
        );
    }
    Some(d)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watch_needs_a_real_source() {
        let url = Url::parse("https://www.youtube.com/watch?v=abc12345678").unwrap();
        let html = r#"<script>var ytInitialPlayerResponse={"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"abc12345678","title":"Test"},"streamingData":{"serverAbrStreamingUrl":"https://example.org/not-a-file"}};</script>"#;
        let doc = page(&url, html, "200").unwrap();
        assert_eq!(doc.title, "Test · YouTube");
        assert_eq!(doc.links[1], url.as_str()); // only the public watch URL, never the SABR URL
        assert_eq!(doc.pictures.len(), 1);
        let limited = page(&url, html, "429").unwrap();
        assert!(limited.pictures.is_empty() && limited.title.contains("429"));
    }
    #[test]
    fn sharp_approved_thumbnails_only() {
        let id = "abc12345678";
        let v = serde_json::json!({"thumbnail":{"thumbnails":[{"width":1280,"url":"https://bad.test/a.jpg"},{"width":720,"url":"https://i.ytimg.com/vi/abc12345678/hq720.jpg?s=1"}]}});
        assert!(thumbnail(&v, id).ends_with("hq720.jpg?s=1"));
        assert!(thumbnail(&v, "123456789ab").ends_with("/123456789ab/hqdefault.jpg"));
    }
    #[test]
    fn short_cards_keep_their_vertical_feed() {
        let html = r#"<script>var ytInitialData=[{"shortsLockupViewModel":{"onTap":{"innertubeCommand":{"reelWatchEndpoint":{"videoId":"1234567890a"}}},"overlayMetadata":{"primaryText":{"content":"One"}}}},{"reelItemRenderer":{"navigationEndpoint":{"reelWatchEndpoint":{"videoId":"1234567890b"}},"headline":{"simpleText":"Two"}}},{"reelItemRenderer":{"navigationEndpoint":{"reelWatchEndpoint":{"videoId":"../invalid"}},"headline":{"simpleText":"Bad"}}}];</script>"#;
        let items = cards(html);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].0, "/shorts/1234567890a");
        assert_eq!(items[1].0, "/shorts/1234567890b");
        assert_eq!(items[0].1.alt, "One");
    }
    #[test]
    fn cards_not_scripts() {
        let html = r#"<script>var ytInitialData = [{"videoRenderer":{"videoId":"abc12345678","title":{"runs":[{"text":"A & B"}]}}},{"videoRenderer":{"videoId":"abc12345678","title":{"simpleText":"Repeat"}}},{"videoRenderer":{"videoId":"../bad","title":{"simpleText":"evil"}}}];</script>"#;
        let u = Url::parse(&search("тест & rust")).unwrap();
        let doc = page(&u, html, "200").unwrap();
        assert_eq!(doc.video_search.as_deref(), Some("тест & rust"));
        assert_eq!(doc.pictures.len(), 1);
        assert_eq!(doc.pictures[0].alt, "A & B");
        assert_eq!(doc.links[1], "/watch?v=abc12345678");
        assert!(
            page(
                &Url::parse("https://youtube.com.other.test/").unwrap(),
                html,
                "200"
            )
            .is_none()
        );
    }
}
