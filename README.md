# Navis

An admin panel for [Laravel Rust](https://crates.io/crates/laravel-rust). Work in progress.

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
