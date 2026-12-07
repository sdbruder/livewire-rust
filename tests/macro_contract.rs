//! The macros' compile-time contract: what a component may declare, and what it may not.

#[test]
fn the_macros_accept_and_reject_the_documented_forms() {
    let cases = trybuild::TestCases::new();

    cases.pass("tests/ui/pass_component.rs");
    cases.pass("tests/ui/pass_computed.rs");

    cases.compile_fail("tests/ui/fail_skip_and_locked.rs");
    cases.compile_fail("tests/ui/fail_view_and_inline.rs");
    cases.compile_fail("tests/ui/fail_unknown_field_option.rs");
    cases.compile_fail("tests/ui/fail_generic.rs");
    cases.compile_fail("tests/ui/fail_tuple_struct.rs");
    cases.compile_fail("tests/ui/fail_authorize_method.rs");
    cases.compile_fail("tests/ui/fail_unknown_method_option.rs");
    cases.compile_fail("tests/ui/fail_unknown_class_option.rs");
    cases.compile_fail("tests/ui/fail_computed_tags.rs");
}
