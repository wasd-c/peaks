//! Canonical immutable map art for the existing Valorant previews.
//! Decoding, crop, scale and use stay with each caller.
//! Keep these as statics rather than repeating include_bytes! at call sites.

pub(crate) static ABYSS: &[u8] = include_bytes!(
    "../../../../src/peaks/ui/assets/riot/valorant/maps/224b0a95-48b9-f703-1bd8-67aca101a61f.png"
);
pub(crate) static ASCENT: &[u8] = include_bytes!(
    "../../../../src/peaks/ui/assets/riot/artwork/valorant-ascent.png"
);
pub(crate) static LOTUS: &[u8] = include_bytes!(
    "../../../../src/peaks/ui/assets/riot/valorant/maps/2fe4ed3a-450a-948b-6d6b-e89a78e680a9.png"
);
