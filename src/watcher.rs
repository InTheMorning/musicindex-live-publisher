//! Drop directory event processing.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use uuid::Uuid;

use crate::livevalue::{dead_payload_with_log, has_payable_routes, is_usable_route};
use crate::{
    DeadBlockSettings, DropFile, LiveValuePayload, LogFacts, ProducerState, dead_payload, parse,
    payload_from_dropfile,
};

const MAX_DROP_FILE_BYTES: u64 = 1024 * 1024;

/// A configured publish target needed by the watcher.
#[derive(Debug, Clone, PartialEq)]
pub struct WatchTarget {
    pub name: String,
    pub event_guid: String,
    /// The dead block title and image of this target (ADR 0029).
    pub dead_block: DeadBlockSettings,
}

/// Filesystem actions that can affect the currently published payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropEventKind {
    Upsert,
    Remove,
}

/// A normalized filesystem event for the drop directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropEvent {
    pub kind: DropEventKind,
    pub path: PathBuf,
}

/// Stateful drop-event processor.
#[derive(Debug)]
pub struct DropWatcher {
    expected_owner: Option<u32>,
    targets: HashMap<String, WatchTarget>,
    path_targets: HashMap<PathBuf, String>,
    blocks: HashMap<PathBuf, BlockIdentity>,
}

/// The track a path is currently publishing, and the block GUID it publishes under.
///
/// A producer rewrites one stable path per track, so the path alone cannot
/// distinguish a rewrite of the current track from a move to the next one.
#[derive(Debug)]
struct BlockIdentity {
    track: TrackIdentity,
    block_guid: String,
    /// `true` when `last_payload` is a track block, `false` for the dead block.
    payable: bool,
    last_payload: LiveValuePayload,
}

/// What makes two drop files the same track.
///
/// Deliberately not whole-file equality. The producer writes twice for a single
/// track when a MusicIndex value-route lookup upgrades the embedded routes, and
/// that second write must stay inside the same block. A track GUID is unique
/// only in its feed, so the GUID identity also holds the feed GUID. It also
/// holds the play ID, because each play of a track is a new block (ADR 0010
/// §The Drop File, Version 2). Artist and title are the fallback for a V4V file
/// that carries no GUID.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TrackIdentity {
    Guid {
        feed_guid: Option<String>,
        track_guid: String,
        play_id: Option<String>,
    },
    ArtistTitle {
        artist: String,
        title: String,
        play_id: Option<String>,
    },
}

fn track_identity(dropfile: &DropFile) -> TrackIdentity {
    match dropfile.track_guid.as_deref() {
        Some(guid) if !guid.trim().is_empty() => TrackIdentity::Guid {
            feed_guid: dropfile.feed_guid.clone(),
            track_guid: guid.to_owned(),
            play_id: dropfile.play_id.clone(),
        },
        _ => TrackIdentity::ArtistTitle {
            artist: dropfile.artist.clone(),
            title: dropfile.title.clone(),
            play_id: dropfile.play_id.clone(),
        },
    }
}

impl DropWatcher {
    /// Creates a drop-event processor for one target.
    pub fn new(target: WatchTarget) -> Self {
        Self::new_targets(vec![target])
    }

    /// Creates a drop-event processor for configured targets.
    pub fn new_targets(targets: Vec<WatchTarget>) -> Self {
        Self {
            expected_owner: None,
            targets: targets
                .into_iter()
                .map(|target| (target.name.clone(), target))
                .collect(),
            path_targets: HashMap::new(),
            blocks: HashMap::new(),
        }
    }

    /// Sets the required drop file owner UID on Unix. `None` disables the check.
    /// Other platforms do not check the owner.
    pub fn set_expected_owner(&mut self, expected_owner: Option<u32>) {
        self.expected_owner = expected_owner;
    }

    /// Computes the startup payload for each configured target (ADR 0029).
    ///
    /// A target's block is its track block only when the producer is
    /// running and a file for that target is present. Every other target's
    /// block is the dead block. Startup always publishes one block for each
    /// target, because it replaces whatever payload a previous run may have
    /// left live on the relay.
    ///
    /// # Errors
    ///
    /// Returns an error when the watch directory cannot be read.
    pub fn startup_payloads(
        &mut self,
        watch_dir: &Path,
        producer: ProducerState,
    ) -> Result<Vec<LiveValuePayload>> {
        let track_payloads = match producer {
            ProducerState::Running => self.scan_track_payloads(watch_dir)?,
            // ADR 0029: a missing producer means every target gets the dead
            // block, so scanning the directory would be wasted work.
            ProducerState::Missing => Vec::new(),
        };

        let present: HashSet<String> = track_payloads
            .iter()
            .map(|payload| payload.event_guid.clone())
            .collect();

        // One read time for every target with no file in this call, so each
        // of their `clear` entries agrees on when the scan found them gone
        // (ADR 0017 §The Time Source).
        let observed_at = SystemTime::now();
        let mut payloads = track_payloads;
        payloads.extend(
            self.targets
                .values()
                .filter(|target| !present.contains(&target.event_guid))
                .map(|target| {
                    dead_payload_with_log(&target.event_guid, &target.dead_block, observed_at)
                }),
        );
        Ok(payloads)
    }

    /// Scans the watch directory for present, parseable track payloads.
    ///
    /// This emits no dead block for a target with no file, and no dead
    /// block for an empty directory. It is the scan half of
    /// [`DropWatcher::startup_payloads`], and it is also what the watch loop
    /// runs when the producer lock returns after being free: ADR 0029 keeps
    /// the dead block already live for a target with no track payload, so a
    /// republish would only repeat it under a new `blockGuid`.
    ///
    /// # Errors
    ///
    /// Returns an error when the watch directory cannot be read.
    pub fn scan_track_payloads(&mut self, watch_dir: &Path) -> Result<Vec<LiveValuePayload>> {
        let mut paths = final_drop_files(watch_dir)?;
        paths.sort();

        paths
            .iter()
            .filter_map(|path| self.payload_for_upsert(path).transpose())
            .collect()
    }

    /// Emits the dead block for each configured target and clears block
    /// identity state.
    ///
    /// ADR 0029: when the producer lock frees, the publisher publishes the
    /// dead block once for each target. A path's block identity must not
    /// survive this call: the next file that lands on a path the producer
    /// reused is a new occupant, not a rewrite of the block that was live
    /// before the producer left, so it must mint a fresh `blockGuid`.
    pub fn producer_missing_payloads(&mut self) -> Vec<LiveValuePayload> {
        self.blocks.clear();
        self.dead_payloads()
    }

    /// Processes one normalized event and returns payloads to emit.
    pub fn process_event(&mut self, event: DropEvent) -> Result<Vec<LiveValuePayload>> {
        if !is_final_drop_file(&event.path) {
            return Ok(Vec::new());
        }
        match event.kind {
            DropEventKind::Upsert => Ok(self
                .payload_for_upsert(&event.path)?
                .into_iter()
                .collect::<Vec<_>>()),
            DropEventKind::Remove => Ok(self
                .dead_for_path(&event.path, SystemTime::now())
                .into_iter()
                .collect()),
        }
    }

    /// Forgets the block of `path` and gives the dead block of the target of
    /// the last valid file at that path. A path with no valid file gives
    /// `None`. ADR 0029 §Publisher Behavior: a removed drop file and a
    /// replacement file that the publisher cannot use publish the dead block.
    fn dead_for_path(&mut self, path: &Path, observed_at: SystemTime) -> Option<LiveValuePayload> {
        let identity = path_identity(path);
        self.blocks.remove(&identity);
        let target_name = self.path_targets.remove(&identity)?;
        self.targets.get(&target_name).map(|target| {
            dead_payload_with_log(&target.event_guid, &target.dead_block, observed_at)
        })
    }

    fn payload_for_upsert(&mut self, path: &Path) -> Result<Option<LiveValuePayload>> {
        // ADR 0029 §Publisher Behavior: a file that the publisher cannot open
        // or read is a file that it cannot use. The watch loop continues.
        let (file, metadata) = match bounded_read::open_regular(path) {
            Ok(opened) => opened,
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "cannot open the drop file; publishing the dead block"
                );
                return Ok(self.dead_for_path(path, SystemTime::now()));
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;

            let owner = metadata.uid();
            if self
                .expected_owner
                .is_some_and(|expected| owner != expected)
                || metadata.mode() & 0o022 != 0
            {
                tracing::warn!(
                    path = %path.display(),
                    owner_uid = owner,
                    expected_uid = ?self.expected_owner,
                    mode = format_args!("{:03o}", metadata.mode() & 0o777),
                    "drop file owner or mode is not safe. Publishing the dead block"
                );
                return Ok(self.dead_for_path(path, SystemTime::now()));
            }
        }
        #[cfg(not(unix))]
        let _ = metadata;
        let bytes = match bounded_read::read_opened(file, path, MAX_DROP_FILE_BYTES) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "cannot read the drop file; publishing the dead block"
                );
                return Ok(self.dead_for_path(path, SystemTime::now()));
            }
        };
        // The read time of the drop file (ADR 0017 §The Time Source): taken
        // right after the read, not after the payload is built or
        // published.
        let observed_at = SystemTime::now();
        // ADR 0029 §Publisher Behavior: a file that the publisher cannot use
        // does not keep the block of the last file. That block can pay the
        // last artist.
        let dropfile = match parse(&bytes) {
            Ok(Some(dropfile)) => dropfile,
            Ok(None) => return Ok(self.dead_for_path(path, observed_at)),
            Err(error) => {
                tracing::warn!(
                    path = %path.display(),
                    %error,
                    "invalid drop file; publishing the dead block"
                );
                return Ok(self.dead_for_path(path, observed_at));
            }
        };

        if !self.targets.contains_key(&dropfile.target) {
            tracing::warn!(
                path = %path.display(),
                target = dropfile.target,
                "drop file for unknown target; publishing the dead block"
            );
            return Ok(self.dead_for_path(path, observed_at));
        }
        let target = &self.targets[&dropfile.target];

        let identity = path_identity(path);
        let track = track_identity(&dropfile);
        // ADR 0024: routes need both GUIDs. ADR 0029: otherwise publish dead.
        let payable = has_payable_routes(&dropfile);
        let block_guid = match self.blocks.get(&identity) {
            // Same track rewritten, or a duplicate filesystem event, with the
            // same kind of block: keep the block GUID, so that retries and
            // route upgrades stay one block.
            Some(block) if block.track == track && block.payable == payable => {
                block.block_guid.clone()
            }
            // A next track, or a change between the dead block and a track
            // block: make a new block GUID. A client skips a block with the
            // GUID of the last block (ADR 0029 §Publisher Behavior).
            _ => fresh_guid(),
        };
        let refused = dropfile
            .value_routes
            .iter()
            .filter(|route| !is_usable_route(route))
            .count();
        if refused > 0 {
            tracing::warn!(
                target = %target.name,
                refused,
                "drop file has a route with no address, or with no split that is a finite number above 0. The block does not carry it"
            );
        }
        let missing_field = [
            ("feed_guid", dropfile.feed_guid.as_deref()),
            ("track_guid", dropfile.track_guid.as_deref()),
        ]
        .into_iter()
        .find_map(|(field, value)| {
            value
                .is_none_or(|guid| guid.trim().is_empty())
                .then_some(field)
        });
        if let Some(field) = missing_field
            && !dropfile.value_routes.is_empty()
        {
            tracing::warn!(
                target = %target.name,
                field,
                "drop file has routes but cannot pay without both GUIDs"
            );
        }
        let mut payload = if !payable {
            dead_payload(&target.event_guid, &block_guid, &target.dead_block)
        } else {
            payload_from_dropfile(&dropfile, &target.event_guid, &block_guid)
        };
        // The show log facts come from the drop file itself (ADR 0017, show
        // log task 002), so a non-payable track still logs its artist and
        // title even though its payload above is the dead block.
        payload.log = Some(LogFacts::track(observed_at, &dropfile));
        let should_emit = !self
            .blocks
            .get(&identity)
            .is_some_and(|block| block.track == track && block.last_payload == payload);
        if !should_emit {
            tracing::debug!(
                path = %path.display(),
                block_guid = %block_guid,
                title = %payload.title,
                "skipping unchanged live value payload"
            );
        }

        self.blocks.insert(
            identity.clone(),
            BlockIdentity {
                track,
                block_guid,
                payable,
                last_payload: payload.clone(),
            },
        );
        self.path_targets.insert(identity, target.name.clone());

        Ok(should_emit.then_some(payload))
    }

    fn dead_payloads(&self) -> Vec<LiveValuePayload> {
        // One read time for the whole transition (ADR 0017 §The Time
        // Source): every target's dead block marks the same moment the
        // producer went missing.
        let observed_at = SystemTime::now();
        self.targets
            .values()
            .map(|target| {
                dead_payload_with_log(&target.event_guid, &target.dead_block, observed_at)
            })
            .collect()
    }
}

/// Returns true for final JSON drop files, false for temp/hidden files.
pub fn is_final_drop_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    !name.starts_with('.')
        && path
            .extension()
            .is_some_and(|extension| extension == "json")
}

fn final_drop_files(watch_dir: &Path) -> Result<Vec<PathBuf>> {
    let paths = fs::read_dir(watch_dir)
        .with_context(|| format!("read watch directory {}", watch_dir.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("read entries from {}", watch_dir.display()))?;

    Ok(paths
        .into_iter()
        .filter(|path| path.is_file() && is_final_drop_file(path))
        .collect())
}

fn path_identity(path: &Path) -> PathBuf {
    path.to_path_buf()
}

fn fresh_guid() -> String {
    Uuid::new_v4().to_string()
}
