# Rustotube Core

A standalone Rust library extracted from [Rustotube](https://github.com/lahudra/Rustotube) 0.15.2. It turns HTML and a subset of CSS into a structured document and positioned fragments. It does not start a browser, make network requests, run JavaScript or load a system web engine.

```rust
use rustotube_core::{Document, Font, layout::Metrics};

// Fixed-width ASCII example. Real hosts should measure their actual fonts
// and respect UTF-16 character boundaries.
struct Mono;
impl Metrics for Mono {
    fn width(&mut self, _: Font, text: &[u16]) -> i32 { text.len() as i32 * 8 }
    fn fit(&mut self, _: Font, text: &[u16], pixels: i32) -> usize {
        text.len().min(pixels.max(0) as usize / 8)
    }
}
let doc = Document::html("<p>Hello, <a href='/docs'>Rust</a>!</p>");
let layout = doc.layout(800, 600, 100, &mut Mono);
assert!(!layout.boxes.is_empty());
assert!(String::from_utf16_lossy(&doc.text).contains("Rust"));
```

## Scope

- HTML tokenization, CSS cascade, text wrapping, links, form metadata and image placeholders.
- Partial block, flex, grid and positioned layout; viewport queries, caret mapping and hit testing. `Document::web` accepts host-supplied styles. `svg::draw` supports a restricted static SVG subset.
- Public YouTube pages support Russian and English labels. `Document::discussion` holds an optional read cursor. The host decides when to request a batch, then passes the bounded response to `youtube::comments::parse` and `append` before laying out the updated document. The library never fetches or posts comments.
- Public page adapters are included. The WinHTTP transport, native UI, QuickJS workers, uBlock lists, media decoder, profiles and MCP server belong to the desktop project. The standalone frame parser uses ordinary HTML parsing without desktop filtering; the internal button prefix is a local constant.
- This is an independent source snapshot, not a standards-complete engine or security boundary. Bound input sizes, validate links before use, and treat output as untrusted. The crate forbids unsafe Rust in its own code, not in dependencies.

## Development

Use stable Rust with edition 2024 support. Run `cargo test --locked` (including the example above) and `cargo clippy --locked --all-targets -- -D warnings`. To use a local checkout, add `rustotube-core = { path = "../Rustotube-core" }` to your dependencies.

Original project code developed by the AI coding agent in FreeHand under the project owner's direction. Third-party dependencies retain their respective terms; see Cargo.lock and licenses/.
