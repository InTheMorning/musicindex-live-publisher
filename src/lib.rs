//! MusicIndex live publisher primitives.
//!
//! This crate starts with the now-playing drop-file contract. Later tasks add
//! transforms, watching, configuration, and publishing.

pub mod config;
pub mod display;
pub mod dropfile;
pub mod liveness;
pub mod livevalue;
pub mod relay;
pub mod show_value;
pub mod showlog;
pub mod watcher;

pub use config::{
    ConfigEditError, ConfigOverrides, DEFAULT_CONFIG_PATH, DEFAULT_SHOW_LOG,
    DEFAULT_SHOW_LOG_RETENTION_DAYS, PublisherConfig, PublisherTarget, RedactedPublisherConfig,
    RedactedPublisherTarget, TargetConfigEdit, TargetConfigSummary, add_target_to_config,
    check_event_ownership, expand_home_path, list_config_targets, list_config_targets_from_str,
    load_config, load_config_bytes, remove_target_from_config, show_config, show_config_from_str,
    validate_relay_endpoint,
};
pub use display::{
    Artwork, ArtworkImage, DISPLAY_FILE_NAME, DISPLAY_SCHEMA, DisplayEntry, DisplayState,
    DisplayTrack, ImageMime, MAX_IMAGE_BYTES, Pairing, read_display_state,
};
pub use display_keys::{
    FundingLink, MAX_FUNDING_LABEL_CHARS, MAX_FUNDING_LINKS, MAX_FUNDING_URL_CHARS,
};
pub use dropfile::{DropFile, PaymentRoute, SCHEMA_VERSION, parse};
pub use liveness::{LOCK_FILE_NAME, ProducerState, probe_producer};
pub use livevalue::{
    DEFAULT_DEAD_BLOCK_TITLE, DeadBlockSettings, LiveValue, LiveValueDestination, LiveValueModel,
    LiveValuePayload, LogFacts, dead_payload, destination_from_payment_route, format_split,
    payload_from_dropfile,
};
pub use relay::{
    DEFAULT_INITIAL_BACKOFF, DEFAULT_MAX_BACKOFF, DEFAULT_REQUEST_TIMEOUT, DisplayOutcome,
    ProvisionedLiveItem, PublishOutcome, RelayClient, RelayPublisher, RelayTarget,
    write_token_file,
};
pub use showlog::{
    PublishResult, SHOW_LOG_SCHEMA, ShowLog, ShowLogArtwork, ShowLogEntry, ShowLogEntryKind,
    format_observed_at,
};
pub use watcher::{DropEvent, DropEventKind, DropWatcher, WatchTarget, is_final_drop_file};
