//! Zero cross-tenant access with the repositories' explicit `organization_id` filters and
//! row-level security both in place:
//!
//! - ATS-001 S1 AC 11: sign-in, sessions, and the S1 repository functions;
//! - ATS-001 S4 AC 5: every operation of the OpenAPI document, called with another
//!   organization's IDs.

mod common;
mod isolation;

#[test]
fn no_session_ever_reads_or_changes_another_organizations_rows() {
    assert!(!ats_core::testing::explicit_tenant_filter_removed());
    isolation::check(24);
}

#[test]
fn no_operation_reaches_another_organization() {
    assert!(!ats_core::testing::explicit_tenant_filter_removed());
    isolation::operations::check(64);
}
