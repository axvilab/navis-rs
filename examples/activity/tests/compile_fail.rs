#[test]
#[ignore = "heavy: builds a trybuild project, and its messages are the stable compiler's; run with --ignored"]
fn misuse_does_not_compile() {
    let cases = trybuild::TestCases::new();
    cases.pass("tests/compile-pass/*.rs");
    cases.compile_fail("tests/compile-fail/*.rs");
}
