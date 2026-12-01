//! The `br` privacy profile (consent and privacy spec §6.2): Brazil.
//!
//! LGPD's 15-day access response, applied to every right. The notices name the LGPD right to review of automated decisions (art. 20).
//! These are product defaults that an operator's counsel should review before production use.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::country_packs::PackId;
use crate::country_packs::privacy::{
    Notices, PrivacyProfile, Purpose, RetentionRule, RightsDeadlines,
};

const PACK: PackId = PackId("br");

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
    .unwrap_or_else(|error| panic!("br notices: {error}"))
});

const RETENTION: RetentionRule = match RetentionRule::new(180, 30, 730) {
    Some(rule) => rule,
    None => panic!("br: invalid retention rule"),
};

pub(super) fn privacy_profile() -> PrivacyProfile {
    PrivacyProfile {
        pack: PACK,
        notices: &NOTICES,
        response_days: RightsDeadlines {
            export: 15,
            erasure: 15,
            review: 15,
        },
        retention: RETENTION,
        legal_hold_days: 0,
        talent_pool_validity_months: 24,
        min_valid_notice_version: BTreeMap::from(Purpose::ALL.map(|purpose| (purpose, 1))),
    }
}
