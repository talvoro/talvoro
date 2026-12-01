//! ATS-001 S1 AC 11 and S4 AC 5: the same properties with every repository's explicit
//! `organization_id` filter removed (a test-only build switch), so row-level security alone
//! separates tenants.
//!
//! Alone in its binary: removing the filter affects the whole process.

mod common;
mod isolation;

#[test]
fn row_level_security_alone_keeps_tenants_apart() {
    ats_core::testing::remove_explicit_tenant_filter();
    assert!(ats_core::testing::explicit_tenant_filter_removed());
    isolation::check(24);
    isolation::operations::check(64);
}
