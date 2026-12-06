//! The typed action builder refuses at compile time what would otherwise do nothing or fail at
//! run time: a closure of the wrong shape, a form without an input, a tone without a notice.

#[test]
fn mistakes_are_compile_errors() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/compile-pass/*.rs");
    cases.compile_fail("tests/compile-fail/*.rs");
}
