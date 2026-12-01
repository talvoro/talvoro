//! The `us` privacy profile (consent and privacy spec §6.2): the United States.
//!
//! State privacy law response times. Federal rules keep applicant records for one year, so erasure during the hold is scheduled, not refused; the notices say so.
//! These are product defaults that an operator's counsel should review before production use.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::country_packs::PackId;
use crate::country_packs::privacy::{
    Notices, PrivacyProfile, Purpose, RetentionRule, RightsDeadlines,
};

const PACK: PackId = PackId("us");

/// `(file name, contents)` of a file in `notices/`.
macro_rules! notice {
    ($file:literal) => {
        ($file, include_str!(concat!("notices/", $file)))
    };
}

static NOTICES: LazyLock<Notices> = LazyLock::new(|| {
    Notices::parse(
        PACK,
        &[
            notice!("privacy.en-US.md"),
            notice!("privacy.pt-BR.md"),
            notice!("ai_scoring.en-US.md"),
            notice!("ai_scoring.pt-BR.md"),
            notice!("interview_recording.en-US.md"),
            notice!("interview_recording.pt-BR.md"),
            notice!("talent_pool.en-US.md"),
            notice!("talent_pool.pt-BR.md"),
        ],
    )
    .unwrap_or_else(|error| panic!("us notices: {error}"))
});

const RETENTION: RetentionRule = match RetentionRule::new(365, 365, 1095) {
    Some(rule) => rule,
    None => panic!("us: invalid retention rule"),
};

pub(super) fn privacy_profile() -> PrivacyProfile {
    PrivacyProfile {
        pack: PACK,
        notices: &NOTICES,
        response_days: RightsDeadlines {
            export: 45,
            erasure: 45,
            review: 45,
        },
        retention: RETENTION,
        legal_hold_days: 365,
        talent_pool_validity_months: 24,
        min_valid_notice_version: BTreeMap::from(Purpose::ALL.map(|purpose| (purpose, 1))),
    }
}
