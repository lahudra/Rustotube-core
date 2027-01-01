//! Public comment previews. A watch document keeps a cursor, not the page JSON.
use super::*;
const PAGE: usize = 20;
const MAX: usize = 60;
#[derive(Clone)]
pub struct Cursor {
    token: String,
    version: String,
    english: bool,
}
impl Cursor {
    pub fn body(&self) -> String {
        serde_json::json!({"context":{"client":{"clientName":"WEB","clientVersion":self.version,"hl":if self.english{"en"}else{"ru"}}},"continuation":self.token}).to_string()
    }
}
struct Comment {
    by: String,
    text: String,
    time: String,
}
#[derive(Default)]
pub struct Batch {
    rows: Vec<Comment>,
    next: Option<String>,
}
pub struct Thread {
    pub write: u16,
    pub more: u16,
    pub marker: usize,
    pub busy: bool,
    pub loaded: usize,
    cursor: Option<Cursor>,
    footer: (usize, usize),
    cards: usize,
    english: bool,
}
fn token(item: &Value) -> Option<String> {
    let value =
        &item["continuationItemRenderer"]["continuationEndpoint"]["continuationCommand"]["token"];
    value
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096 && s.bytes().all(|b| b.is_ascii_graphic()))
        .map(str::to_owned)
}
fn initial(source: &str, english: bool) -> Option<Cursor> {
    let (_, s) = source.split_once("\"INNERTUBE_CLIENT_VERSION\"")?;
    let version = serde_json::Deserializer::from_str(s.trim_start().strip_prefix(':')?)
        .into_iter::<String>()
        .next()?
        .ok()?;
    if version.is_empty()
        || version.len() > 48
        || !version.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        return None;
    }
    // Do not confuse sidebar, live chat and reply continuations with comments.
    for (pos, _) in source
        .match_indices("\"sectionIdentifier\":\"comment-item-section\"")
        .take(4)
    {
        let (i, key) = source[..pos]
            .rmatch_indices("\"itemSectionRenderer\"")
            .next()?;
        if pos - i > 65536 {
            continue;
        }
        let Some(o) = object(&source[i + key.len()..]) else {
            continue;
        };
        if o["targetId"] == "comments-section"
            && let Some(t) = o["contents"].as_array()?.iter().find_map(token)
        {
            return Some(Cursor {
                token: t,
                version,
                english,
            });
        }
    }
    None
}
fn clean(t: &str, max: usize) -> String {
    t.split_whitespace()
        .flat_map(|part| part.chars().chain(std::iter::once(' ')))
        .filter(|c| !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(max)
        .collect::<String>()
        .trim_end()
        .to_owned()
}
fn comment(t: &Value, mutations: &[Value]) -> Option<Comment> {
    let legacy = &t["comment"]["commentRenderer"];
    let (by, body, time) = if !legacy.is_null() {
        let body = legacy["contentText"]["runs"]
            .as_array()?
            .iter()
            .take(64)
            .filter_map(|r| r["text"].as_str())
            .collect::<String>();
        (
            text(&legacy["authorText"]),
            body,
            text(&legacy["publishedTimeText"]),
        )
    } else {
        let model = &t["commentViewModel"]["commentViewModel"];
        let id = model["commentId"].as_str()?;
        let c = mutations
            .iter()
            .take(256)
            .map(|v| &v["payload"]["commentEntityPayload"])
            .find(|c| {
                c["properties"]["commentId"] == id
                    || model["commentKey"]
                        .as_str()
                        .is_some_and(|key| c["key"] == key)
            })?;
        (
            c["author"]["displayName"].as_str()?.into(),
            c["properties"]["content"]["content"].as_str()?.into(),
            c["properties"]["publishedTime"]
                .as_str()
                .unwrap_or_default()
                .into(),
        )
    };
    let text = clean(&body, 1000);
    (!text.is_empty()).then(|| Comment {
        by: clean(&by, 64),
        text,
        time: clean(&time, 40),
    })
}
pub fn parse(body: &[u8]) -> Option<Batch> {
    if body.len() > 1024 * 1024
        || body
            .iter()
            .filter(|b| matches!(b, b'[' | b'{' | b','))
            .take(45001)
            .count()
            > 45000
    {
        return None;
    }
    let o: Value = serde_json::from_slice(body).ok()?;
    let mutations = o
        .pointer("/frameworkUpdates/entityBatchUpdate/mutations")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut batch = Batch::default();
    for action in ["onResponseReceivedEndpoints", "onResponseReceivedActions"]
        .iter()
        .filter_map(|k| o[*k].as_array())
        .flatten()
        .take(12)
    {
        for key in [
            "reloadContinuationItemsCommand",
            "appendContinuationItemsAction",
        ] {
            let command = &action[key];
            if command["targetId"]
                .as_str()
                .is_some_and(|id| id != "comments-section")
            {
                continue;
            }
            for item in command["continuationItems"]
                .as_array()
                .into_iter()
                .flatten()
                .take(100)
            {
                if let Some(t) = token(item) {
                    batch.next = Some(t)
                } else if batch.rows.len() < PAGE
                    && let Some(c) = comment(&item["commentThreadRenderer"], mutations)
                {
                    batch.rows.push(c)
                }
            }
        }
    }
    (!batch.rows.is_empty()).then_some(batch)
}
fn action(d: &mut Document, id: u16, t: &str) {
    d.span(
        t,
        Style {
            link: id,
            ..style(15, BOLD, 0x59afff)
        },
    );
    d.line(18);
}
pub(super) fn mount(d: &mut Document, source: &str, id: &str, english: bool) {
    let marker = d.items.len();
    let write = d.links.len() as u16 + 1;
    let more = write + 1;
    let lang = if english { "&hl=en" } else { "" };
    d.links.push(format!(
        "https://www.youtube.com/watch?v={id}{lang}#comments"
    ));
    d.links.push(String::new());
    d.items.push(Item::Rule);
    d.line(16);
    label(
        d,
        if english {
            "Comments"
        } else {
            "Комментарии"
        },
        20,
        true,
        INK,
        10,
    );
    action(
        d,
        write,
        if english {
            "Add a comment on YouTube  ↗"
        } else {
            "Написать комментарий на YouTube  ↗"
        },
    );
    let footer = (d.items.len(), d.text.len());
    let cursor = initial(source, english);
    label(
        d,
        match (cursor.is_some(), english) {
            (true, true) => "Scroll to load comments",
            (true, false) => "Прокрутите, чтобы прочитать комментарии",
            (false, true) => "No public preview. Open the discussion on YouTube.",
            (false, false) => "Предпросмотр недоступен. Откройте обсуждение на YouTube.",
        },
        15,
        false,
        0xaaaaaa,
        12,
    );
    d.discussion = Some(Box::new(Thread {
        write,
        more,
        marker,
        busy: false,
        loaded: 0,
        cursor,
        footer,
        cards: d.items.len(),
        english,
    }));
}
impl Thread {
    pub fn pending(&self) -> bool {
        self.loaded == 0 && !self.busy && self.cursor.is_some()
    }
    pub fn begin(&mut self, manual: bool) -> Option<Cursor> {
        if self.busy || (!manual && self.loaded > 0) {
            return None;
        }
        let cursor = self.cursor.clone()?;
        self.busy = true;
        Some(cursor)
    }
}
pub fn append(d: &mut Document, result: Option<Batch>) {
    let Some(mut state) = d.discussion.take() else {
        return;
    };
    state.busy = false;
    let en = state.english;
    // Recommendation picture IDs and links stay unchanged on reflow.
    let mut cards = d.items.split_off(state.cards);
    d.items.truncate(state.footer.0);
    d.text.truncate(state.footer.1);
    if let Some(batch) = result {
        for row in batch.rows.into_iter().take(MAX - state.loaded) {
            // Two 22px indents leave space for a local initial, without fetching avatars.
            d.span(
                &row.by,
                Style {
                    indent: 2,
                    ..style(14, BOLD, INK)
                },
            );
            if !row.time.is_empty() {
                d.span(
                    &format!("  ·  {}", row.time),
                    Style {
                        indent: 2,
                        ..style(14, 0, 0xaaaaaa)
                    },
                );
            }
            d.line(3);
            d.span(
                &row.text,
                Style {
                    indent: 2,
                    ..style(16, 0, INK)
                },
            );
            d.line(20);
            state.loaded += 1;
        }
        state.cursor = state.cursor.take().and_then(|mut c| {
            let next = batch.next.filter(|n| *n != c.token && state.loaded < MAX)?;
            c.token = next;
            Some(c)
        });
        state.footer = (d.items.len(), d.text.len());
        if state.cursor.is_some() {
            action(
                d,
                state.more,
                if en {
                    "Show more comments"
                } else {
                    "Ещё комментарии"
                },
            )
        }
    } else {
        state.cursor = None;
        label(
            d,
            if en {
                "Comments unavailable here. Open the discussion on YouTube."
            } else {
                "Не удалось загрузить комментарии. Откройте обсуждение на YouTube."
            },
            15,
            false,
            0xaaaaaa,
            18,
        );
    }
    state.cards = d.items.len();
    for card in &mut cards {
        if let Item::Image { id, pos, .. } = card {
            *pos = d.text.len() as u32;
            d.text.extend(d.pictures[*id as usize].alt.encode_utf16());
            d.text.push(10)
        }
    }
    d.items.extend(cards);
    d.discussion = Some(state);
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> Document {
        let url = Url::parse("https://www.youtube.com/watch?v=abc12345678&hl=en").unwrap();
        let source = r#"<script>var cfg={"INNERTUBE_CLIENT_VERSION":"2.20250101.00.00"};var ytInitialPlayerResponse={"playabilityStatus":{"status":"OK"},"videoDetails":{"videoId":"abc12345678","title":"Example"}};var ytInitialData=[{"itemSectionRenderer":{"contents":[{"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"read1"}}}}],"sectionIdentifier":"comment-item-section","targetId":"comments-section"}},{"videoRenderer":{"videoId":"abc12345679","title":{"simpleText":"Next video"}}}]</script>"#;
        page(&url, source, "200").unwrap()
    }
    fn response(token: &str) -> Batch {
        let mut items = vec![
            json!({"commentThreadRenderer":{"commentViewModel":{"commentViewModel":{"commentId":"a"}}}}),
        ];
        items.extend((0..28).map(|_|json!({"commentThreadRenderer":{"comment":{"commentRenderer":{"authorText":{"simpleText":"Guest"},"contentText":{"runs":[{"text":"old"},{"text":" format"}]}}}}})));
        items.push(json!({"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":token}}}}));
        let payload = json!({"onResponseReceivedEndpoints":[{"reloadContinuationItemsCommand":{"targetId":"comments-section","continuationItems":items}}],"frameworkUpdates":{"entityBatchUpdate":{"mutations":[{"payload":{"commentEntityPayload":{"properties":{"commentId":"a","content":{"content":"Test 🦀"}},"author":{"displayName":"@rust"}}}}]}}});
        parse(payload.to_string().as_bytes()).unwrap()
    }
    #[test]
    fn comments_are_lazy_bounded_and_preserve_recommendations() {
        let mut d = fixture();
        let links = d.links.clone();
        let thread = d.discussion.as_mut().unwrap();
        assert!(!thread.busy && thread.loaded == 0);
        let request = thread.begin(false).unwrap().body();
        assert!(request.contains("read1") && request.contains("\"hl\":\"en\""));
        assert!(thread.begin(true).is_none());
        for i in 1..=3 {
            append(&mut d, Some(response(&format!("next{i}"))));
            let t = d.discussion.as_mut().unwrap();
            assert_eq!(t.loaded, 20 * i);
            assert!(t.begin(false).is_none());
            assert_eq!(t.begin(true).is_some(), i < 3);
            let text = String::from_utf16_lossy(&d.text);
            assert!(
                text.contains("@rust") && text.contains("old format") && text.contains("Test 🦀")
            );
            assert_eq!(text.matches("Next video").count(), 1);
            assert_eq!(links, d.links);
            let Some(Item::Image { pos, .. }) = d.items.last() else {
                panic!()
            };
            assert_eq!(
                String::from_utf16_lossy(&d.text[*pos as usize..]),
                "Next video\n"
            );
        }
    }
    #[test]
    fn unavailable_discussion_is_not_retried_on_every_frame() {
        let mut d = fixture();
        append(&mut d, None);
        let t = d.discussion.as_mut().unwrap();
        assert!(t.begin(false).is_none());
        assert!(d.links[t.write as usize - 1].starts_with("https://www.youtube.com/watch?v="));
        assert!(parse(b"not json").is_none());
        assert!(parse(&vec![0; 1024 * 1024 + 1]).is_none());
        assert!(parse(b"{\"onResponseReceivedEndpoints\":[]}").is_none());
    }
}
