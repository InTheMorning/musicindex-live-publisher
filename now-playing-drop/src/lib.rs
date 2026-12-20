//! Shared drop-file and producer-lock code.

pub mod display;
pub mod instance;
pub mod lock;
pub mod merge;
pub mod payment_route;
pub mod picture;
pub mod route_service;
pub mod show_value;
pub mod sink;
#[cfg(any(test, feature = "test-server"))]
pub mod test_server;
pub use instance::InstanceSettings;
pub use lock::{LOCK_FILE_NAME, LOCK_WAIT_LIMIT, ProducerLock, open_lock_file, wait_for_lock};
pub use payment_route::PaymentRoute;

use serde::Serialize;
/// The medium group of a feed pair: the rule of the index (Stophammer ADR 0110 §1.1).
pub use stophammer_parser::medium_group::MediumGroup;

/// The drop file value of `group` (ADR 0055 R-DROP-5, musicindex ADR 0149
/// R-PODSEARCH-5 item 5). The file names only the group `podcast`. No key is
/// the group `music`.
#[must_use]
pub fn group_field(group: MediumGroup) -> Option<&'static str> {
    (group == MediumGroup::Podcast).then(|| group.name())
}

/// The group of a drop file or state value. Only the exact value `podcast`
/// gives the group `podcast`. Each other value, and no value, is `music`.
#[must_use]
pub fn group_from_field(value: Option<&str>) -> MediumGroup {
    match value.and_then(MediumGroup::from_name) {
        Some(MediumGroup::Podcast) => MediumGroup::Podcast,
        _ => MediumGroup::Music,
    }
}

/// Version 3 drop-file fields written by now-playing producers.
#[derive(Debug, Clone, Serialize)]
pub struct Version3DropFile<'a> {
    /// The drop-file schema identifier.
    pub schema: &'static str,
    /// The target name.
    pub target: &'a str,
    /// The track artist.
    pub artist: &'a str,
    /// The track title.
    pub title: &'a str,
    /// The track duration in seconds.
    pub duration_secs: Option<f64>,
    /// The track image reference.
    pub image: Option<&'a str>,
    /// The feed GUID.
    pub feed_guid: Option<&'a str>,
    /// The track GUID.
    pub track_guid: Option<&'a str>,
    /// The track album.
    pub album: Option<&'a str>,
    /// The index title of the feed of the track (ADR 0054). The key is
    /// absent when the producer does not know the title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feed_title: Option<&'a str>,
    /// The medium group of the feed pair (ADR 0055 R-DROP-5). The producer
    /// writes only `podcast`, from [`group_field`]. The key is absent for the
    /// group `music`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<&'static str>,
    /// The play identifier.
    pub play_id: Option<String>,
    /// The payment routes for this track.
    pub value_routes: Vec<PaymentRoute>,
    /// The source of the payment routes.
    pub value_routes_source: Option<&'static str>,
}
