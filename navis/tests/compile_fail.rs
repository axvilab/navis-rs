//! The typed action builder refuses at compile time what would otherwise do nothing or fail at
//! run time: a closure of the wrong shape, a form without an input, a tone without a notice.
//!
//! Ignored by default: trybuild builds a project of its own with every dependency, which is slow
//! and heavy. Run it with
//! `cargo test -p navis --features sqlite --test compile_fail -- --ignored`.

#[test]
#[ignore = "heavy: builds a trybuild project; run with --ignored"]
fn mistakes_are_compile_errors() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/compile-pass/*.rs");
    cases.compile_fail("tests/compile-fail/*.rs");
}
