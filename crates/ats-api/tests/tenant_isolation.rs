//! ATS-001 S1 AC 11: zero cross-tenant access through every S1 operation, with the
//! repositories' explicit `organization_id` filters and row-level security both in place.

mod common;
mod isolation;

#[test]
fn no_session_ever_reads_or_changes_another_organizations_rows() {
    assert!(!ats_core::testing::explicit_tenant_filter_removed());
    isolation::check(24);
}
