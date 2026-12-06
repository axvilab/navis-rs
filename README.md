# Navis

An admin panel for [Laravel Rust](https://crates.io/crates/laravel-rust). Work in progress.

Navis works with strict templates: an application may set MiniJinja's
`UndefinedBehavior::Strict` in its views hook, and every Navis page still renders.

## Languages

The panel speaks English, German, Spanish, French, Italian, Japanese, Dutch, Polish, Brazilian
Portuguese, Turkish, Ukrainian and Simplified Chinese. Each language is one JSON file in
`navis/lang/`, keyed by the English text.

```rust
Panel::<User>::new()
    .languages([Language::Uk, Language::En, Language::De]) // the first is the default
    .translations(Language::Uk, include_str!("../lang/uk.json")) // your resources' words
```

If a translation reads wrong or stiff in your language,
corrections are welcome: open an issue or a pull request against that file.

## Content-Security-Policy

The panel's pages are sent with a strict Content-Security-Policy: scripts, styles and pictures
come from your application's own origin. A picture from another host, such as one in a Markdown
field (`![](https://cdn.example.com/a.png)`), is blocked until you allow that host:

```rust
use navis::csp::{Csp, Source};

Panel::<User>::new()
    .content_security_policy(Csp::new().img(Source::host("cdn.example.com")))
```

`Csp` also adds sources for scripts, styles, fonts, requests and frames, and a `report_uri`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. The third-party files the crate ships (htmx, its morph extension, the Lucide icons)
are listed with their licenses in [`navis/THIRD-PARTY-LICENSES`](navis/THIRD-PARTY-LICENSES).
