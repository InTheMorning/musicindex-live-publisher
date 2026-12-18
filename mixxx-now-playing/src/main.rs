mod cli;
mod config;

use anyhow::{Context, Result, anyhow};
use display_keys::{FundingLink, file_funding};
use mixxx_now_playing::classify::is_v4v_track;
use mixxx_now_playing::connector::{
    Action, Coordinator, DeviceEvent, DeviceLocation, DisplayState, DisplayTrack, FADE_NOW,
    Outcome, Row, STATE_REQUEST, open_device, pump, send_command, spawn_reader,
};
use mixxx_now_playing::display::{
    Artwork, DisplayOutput, ShownTrack, artwork_from, file_artwork, funding_for_track,
    write_null_at_exit,
};
use mixxx_now_playing::expiry::Expiry;
use mixxx_now_playing::history::{HistoryWatcher, TrackRow};
use mixxx_now_playing::lock::{MixxxLock, MixxxLockHeld};
use mixxx_now_playing::musicindex::{
    ResolvedRouteResult, RouteRequestStatus, ValueRouteResolver, ValueRoutesSource,
    apply_resolution_to_tags, result_matches_current,
};
use mixxx_now_playing::render::{
    TrackDisplay, render_metadata_json_with_routes, render_metadata_text_with_routes,
    render_now_playing_line,
};
use now_playing_drop::{
    ProducerLock,
    show_value::{ShowValue, read_show_value},
    sink::{OutputFile, Presence, remove_file_if_exists},
};

use mixxx_now_playing::row_tags::read_row_tags;
#[cfg(unix)]
use signal_hook::consts::signal::{SIGINT, SIGTERM};
#[cfg(unix)]
use signal_hook::iterator::Signals;
use std::cell::RefCell;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tracing_subscriber::EnvFilter;

/// ADR 0046 §The Play Marker assigns a distinct ICY title to each play.
const PLAY_MARKER: char = '\u{2060}';

fn main() -> Result<()> {
    let args: Vec<OsString> = std::env::args_os().collect();
    // ADR 0007: the command needs no producer options, no configuration and
    // no log subscriber. Its exit code is its result.
    if args.get(1).is_some_and(|arg| arg == "command") {
        process::exit(command_main(&args[2..]));
    }

    let mut cli = cli::Cli::parse(args)?;
    init_tracing()?;
    let config = config::ResolvedConfig::resolve(&cli)?;
    // With `--instance`, the target comes from the instance configuration.
    cli.target.clone_from(&config.target);

    if cli.verbose {
        println!("Mixxx DB: {}", config.db_file.display());
        println!("Now-playing file: {}", config.txt_file.display());
        println!("Metadata file: {}", config.id3_file.display());
        println!("V4V root: {}", config.v4v_root.display());
        println!("MusicIndex endpoint: {}", config.musicindex_endpoint);
        println!("MusicIndex API enabled: {}", !cli.no_api);
        if let Some(display_dir) = config.display_dir.as_deref() {
            println!("Display directory: {}", display_dir.display());
        }
    }

    match run(&cli, &config) {
        // ADR 0021: a refused Mixxx lock gives exit status 3. The unit
        // template stops the restart for this status.
        Err(error) if error.downcast_ref::<MixxxLockHeld>().is_some() => {
            eprintln!("Error: {error:#}");
            process::exit(EXIT_MIXXX_LOCK_HELD);
        }
        other => other,
    }
}

/// The exit code of a producer that does not get the Mixxx lock (ADR 0021).
const EXIT_MIXXX_LOCK_HELD: i32 = 3;

/// The exit code for a command line that is not correct (ADR 0007).
const EXIT_USAGE: i32 = 2;

/// Runs `mixxx-now-playing command` and gives its exit code (ADR 0007 §The
/// Command Line).
///
/// The command writes one line to stderr for each result other than success.
/// It does not take the producer lock, and it does not change a drop file.
fn command_main(args: &[OsString]) -> i32 {
    let command = match cli::CommandCli::parse(args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!(
                "mixxx-now-playing command: {error:#}. {}",
                cli::COMMAND_USAGE
            );
            return EXIT_USAGE;
        }
    };
    // The timeout is one limit for the full command, the device open too.
    let Some(deadline) = Instant::now().checked_add(command.timeout) else {
        eprintln!(
            "mixxx-now-playing command: --timeout is too large. {}",
            cli::COMMAND_USAGE
        );
        return EXIT_USAGE;
    };
    let code = match command.name {
        cli::CommandName::FadeNow => FADE_NOW,
    };
    let outcome = match open_command_device(&command.connector_card) {
        Ok((events, mut writer)) => send_command(&events, &mut writer, code, deadline),
        Err(error) => {
            eprintln!("mixxx-now-playing command: not sent: {error:#}");
            return Outcome::NotSent.exit_code();
        }
    };
    match outcome {
        Outcome::Done => {}
        Outcome::Refused => eprintln!("mixxx-now-playing command: the mapping refused the command"),
        Outcome::NotSent => eprintln!(
            "mixxx-now-playing command: not sent: no heartbeat of the connector mapping arrived"
        ),
        Outcome::Unknown => eprintln!(
            "mixxx-now-playing command: no answer arrived. The command can have run. Check the deck state before you repeat it."
        ),
    }
    outcome.exit_code()
}

/// Opens the raw MIDI device of the connector card for the command.
///
/// One thread reads the device with `pump`. It stays blocked in its read
/// until the process exits, because the process exits at once after the
/// result.
///
/// # Errors
///
/// Returns an error when the card lookup, the open or the thread start fails.
fn open_command_device(card_id: &str) -> Result<(mpsc::Receiver<DeviceEvent>, File)> {
    let (reader, writer) = open_device(&DeviceLocation::system(card_id))?;
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("connector-command".to_owned())
        .spawn(move || {
            // The command needs no wake-up. The receiver of `wake` is gone,
            // and `pump` ignores that.
            let (wake, _) = mpsc::channel();
            let _ = pump(reader, &sender, &wake);
        })
        .context("spawn connector-command thread")?;
    Ok((receiver, writer))
}

/// Starts the log subscriber. It writes to stderr and reads `RUST_LOG`.
///
/// # Errors
///
/// Returns an error when a subscriber is already set.
fn init_tracing() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .try_init()
        .map_err(|error| anyhow!("initialize tracing subscriber: {error}"))
}

fn run(cli: &cli::Cli, config: &config::ResolvedConfig) -> Result<()> {
    if cli.once {
        // `--once` never starts the connector.
        let mut runtime = Runtime::new(cli, config, false)?;
        runtime.process_pass(Instant::now())?;
        runtime.wait_for_once_route_resolution()?;
        return Ok(());
    }

    // ADR 0021: the producer takes the Mixxx lock before the producer lock.
    // The holder name is the instance, or the drop directory without an
    // instance. The `_mixxx_lock` binding keeps the lock alive for the rest
    // of this function.
    let drop_dir = drop_directory(&config.id3_file)?;
    let holder = cli
        .instance
        .clone()
        .unwrap_or_else(|| drop_dir.display().to_string());
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| {
            anyhow!("ADR 0021 §One Mixxx Producer At A Time: watch mode needs XDG_RUNTIME_DIR")
        })?;
    let _mixxx_lock = MixxxLock::acquire(&runtime_dir, &holder)?;

    // The template unit makes the drop directory. A run by hand can have no
    // drop directory, so the producer makes it before the lock file.
    fs::create_dir_all(&drop_dir)
        .with_context(|| format!("create drop directory {}", drop_dir.display()))?;

    // `Runtime::new` writes to the drop directory. The producer must hold
    // the lock first. The `_lock` binding keeps the lock alive for the rest
    // of this function.
    let _lock = ProducerLock::acquire(&drop_dir)
        .with_context(|| format!("acquire producer lock in {}", drop_dir.display()))?;

    let mut runtime = Runtime::new(cli, config, !cli.no_connector)?;

    let _cleanup = ShutdownCleanup::new(
        config.id3_file.clone(),
        Rc::clone(&runtime.now_playing),
        config.display_dir.clone(),
    );
    let (terminated, wakeup, wake_sender) = install_signal_flags()?;
    let connector_events = runtime.start_connector(&wake_sender);
    drop(wake_sender);
    let poll_interval = Duration::from_secs_f64(cli.poll_secs);
    let mut liveness = MixxxLiveness::new(LIVENESS_CHECK_INTERVAL);
    loop {
        if terminated.load(Ordering::Relaxed) || !liveness.is_running(Instant::now()) {
            break;
        }
        if let Some(events) = connector_events.as_ref() {
            runtime.drain_connector_events(events);
        }
        runtime.process_pass(Instant::now())?;
        sleep_interruptibly(poll_interval, &wakeup);
    }

    // ADR 0008 §The Song File For `butt`: the song file holds no text at
    // exit. It is never deleted. This call covers the ordinary exit path.
    // `ShutdownCleanup` covers an early return above it.
    runtime
        .now_playing
        .borrow_mut()
        .set(Presence::Present(String::new()))?;
    runtime.metadata.set(Presence::Absent)?;
    // ADR 0008 §The Display State: `ShutdownCleanup` writes the display state
    // `null` on every exit path.
    Ok(())
}

/// Writes the display state. A display failure gives a warning. It never
/// stops the producer, so the payment path does not change.
fn write_display(output: &mut DisplayOutput, track: Option<ShownTrack<'_>>) {
    if let Err(error) = output.write(track) {
        tracing::warn!(
            dir = %output.dir().display(),
            error = %format!("{error:#}"),
            "display write failed"
        );
    }
}

/// Returns the drop directory, the parent directory of the metadata output.
///
/// # Errors
///
/// Returns an error when `id3_file` has no parent directory.
fn drop_directory(id3_file: &Path) -> Result<PathBuf> {
    match id3_file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => Ok(parent.to_path_buf()),
        Some(_) => Ok(PathBuf::from(".")),
        None => Err(anyhow!(
            "id3 file {} has no parent directory",
            id3_file.display()
        )),
    }
}

fn render_metadata_content(
    cli: &cli::Cli,
    display: TrackDisplay<'_>,
    value_routes_source: ValueRoutesSource,
    show_value: Option<&ShowValue>,
) -> Result<String> {
    match cli.format {
        cli::OutputFormat::Text => Ok(render_metadata_text_with_routes(
            display,
            value_routes_source,
        )),
        cli::OutputFormat::Json => {
            render_metadata_json_with_routes(display, &cli.target, value_routes_source, show_value)
        }
    }
}

#[derive(Debug, Default)]
struct RuntimeState {
    current: Option<CurrentTrack>,
    pending_route_lookup: bool,
}

impl RuntimeState {
    fn clear(&mut self) {
        self.current = None;
        self.pending_route_lookup = false;
    }
}

/// The rendered source of the present track. A resume writes the drop file
/// again from it.
#[derive(Debug)]
struct CurrentTrack {
    hist_id: i64,
    artist: String,
    title: String,
    album: Option<String>,
    tags: mixxx_now_playing::tags::TrackTags,
    routes_source: ValueRoutesSource,
    /// False for a non-V4V track, or a V4V track with tags the producer
    /// could not read (ADR 0014). `write_current` then ignores `tags` and
    /// writes an empty `value_routes`, so a MusicIndex tag of a non-V4V
    /// file can never become a route.
    payable: bool,
    file_funding: Vec<FundingLink>,
    fresh_funding: Vec<FundingLink>,
    /// The index title of the feed, from the route lookup (ADR 0054).
    feed_title: Option<String>,
}

/// The artwork input of a history row for the display output.
#[derive(Debug)]
enum ArtworkInput {
    /// A row that is not V4V. The producer reads the picture of its file.
    File,
    /// A V4V row with its `MusicIndex Image` value and its picture data,
    /// from the one tag read of the row.
    V4v {
        image_tag: Option<String>,
        picture: Option<Vec<u8>>,
    },
    /// A file that the producer could not read.
    Unreadable,
}

#[derive(Debug)]
struct Runtime<'a> {
    cli: &'a cli::Cli,
    config: &'a config::ResolvedConfig,
    watcher: HistoryWatcher,
    now_playing: Rc<RefCell<OutputFile>>,
    metadata: OutputFile,
    state: RuntimeState,
    resolver: ValueRouteResolver,
    coordinator: Coordinator,
    connector_writer: Option<File>,
    /// The display output. `None` when `--display-dir` is not set.
    display: Option<DisplayOutput>,
    /// The artwork of the latest history row. The display link applies
    /// only to that row, so a resume or a relink uses it with no new read.
    row_artwork: Option<Artwork>,
    /// True after a new history row, until the display output gets it.
    row_artwork_changed: bool,
    /// The song line of the previous play. The empty line of a `Null`
    /// state does not change it (ADR 0046 §The Play Marker).
    previous_play_line: String,
    /// The line for the current play, keyed by its display identity (ADR 0046).
    current_display_line: Option<(u64, String)>,
    /// The last show value read error of ADR 0052.
    show_value_error: Option<String>,
}

impl<'a> Runtime<'a> {
    fn new(cli: &'a cli::Cli, config: &'a config::ResolvedConfig, connector: bool) -> Result<Self> {
        ensure_output_parent(&config.txt_file)?;
        ensure_output_parent(&config.id3_file)?;
        let mut now_playing = OutputFile::with_whole_second_steps(&config.txt_file);
        let mut metadata = OutputFile::new(&config.id3_file);
        let previous_play_line = fs::read_to_string(&config.txt_file)
            .ok()
            .and_then(|contents| contents.lines().next().map(str::to_owned))
            .unwrap_or_default();
        // ADR 0008 §The Song File For `butt`: the song file holds no text at
        // startup. It is never deleted. The metadata (drop) file keeps its
        // present behavior.
        now_playing.set(Presence::Present(String::new()))?;
        metadata.set(Presence::Absent)?;
        let resolver =
            ValueRouteResolver::new(!cli.no_api, &config.musicindex_endpoint, cli.api_timeout)?;
        let watcher = HistoryWatcher::open(&config.db_file)?;
        // ADR 0008 §The Display State: the display state is `null` at
        // startup.
        let display = config.display_dir.as_ref().map(|dir| {
            let mut display = DisplayOutput::new(dir);
            if let Err(error) = display.start() {
                tracing::warn!(
                    dir = %dir.display(),
                    error = %format!("{error:#}"),
                    "display output did not start"
                );
            }
            display
        });

        Ok(Self {
            cli,
            config,
            watcher,
            now_playing: Rc::new(RefCell::new(now_playing)),
            metadata,
            state: RuntimeState::default(),
            resolver,
            coordinator: Coordinator::new(connector, Instant::now()),
            connector_writer: None,
            display,
            row_artwork: None,
            row_artwork_changed: false,
            previous_play_line,
            current_display_line: None,
            show_value_error: None,
        })
    }

    /// Starts the connector reader when the connector is on.
    ///
    /// The reader gets a clone of the wake-up sender, so a MIDI message ends
    /// the sleep of the poll loop at once. A reader that cannot start gives
    /// the history-only mode.
    fn start_connector(&mut self, wake: &mpsc::Sender<()>) -> Option<mpsc::Receiver<DeviceEvent>> {
        if !self.coordinator.connector_enabled() {
            return None;
        }
        let (sender, receiver) = mpsc::channel();
        let location = DeviceLocation::system(self.cli.connector_card.clone());
        match spawn_reader(location, sender, wake.clone()) {
            Ok(_handle) => Some(receiver),
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "connector reader did not start");
                self.coordinator.device_unavailable();
                None
            }
        }
    }

    /// Gives each waiting connector event to the `Coordinator`.
    fn drain_connector_events(&mut self, events: &mpsc::Receiver<DeviceEvent>) {
        while let Ok(event) = events.try_recv() {
            match event {
                DeviceEvent::DeviceOpened(writer) => {
                    tracing::debug!(card = %self.cli.connector_card, "connector device opened");
                    self.connector_writer = Some(writer);
                    self.coordinator.device_opened();
                }
                DeviceEvent::ControlChange { cc, time } => {
                    self.coordinator.control_change(cc, time);
                }
                DeviceEvent::DeviceClosed => {
                    tracing::debug!(card = %self.cli.connector_card, "connector device closed");
                    self.connector_writer = None;
                    self.coordinator.device_closed();
                }
                DeviceEvent::DeviceUnavailable(error) => {
                    tracing::debug!(card = %self.cli.connector_card, %error, "connector device unavailable");
                    self.connector_writer = None;
                    self.coordinator.device_unavailable();
                }
            }
        }
    }

    /// Does one pass after the connector events: the mode change, the deck
    /// changes and the expiry, then the API results, then the history poll.
    fn process_pass(&mut self, now: Instant) -> Result<()> {
        let actions = self.coordinator.update(now);
        self.perform(&actions)?;
        self.apply_display_change()?;
        self.apply_completed_value_routes()?;

        if !self.coordinator.history_allowed() {
            return Ok(());
        }
        let Some(row) = self.watcher.poll()? else {
            return Ok(());
        };

        self.process_track(&row, now)
    }

    fn perform(&mut self, actions: &[Action]) -> Result<()> {
        for action in actions {
            match *action {
                Action::SendStateRequest => self.send_state_request(),
                Action::RemoveFile => self.metadata.set(Presence::Absent)?,
                Action::WriteFile { duration } => self.write_current(duration)?,
            }
        }
        Ok(())
    }

    /// Writes the song file when the display state changed (ADR 0008 §The
    /// Song File For `butt`). A track gives its title line. `Null` gives a
    /// file with no text.
    ///
    /// # Errors
    ///
    /// Returns an error when the file write fails.
    fn apply_display_change(&mut self) -> Result<()> {
        let change = self.coordinator.take_display_change();
        if let Some(state) = change.as_ref() {
            let line = self.song_line_for_display_state(state);
            self.now_playing.borrow_mut().set(Presence::Present(line))?;
        }
        let artwork_changed = std::mem::take(&mut self.row_artwork_changed);
        if change.is_some() || artwork_changed {
            self.apply_display_output();
        }
        Ok(())
    }

    /// Gives the song line for a display state (ADR 0046 §The Play Marker).
    ///
    /// A new play gets the marker when the line of the previous play has no
    /// marker. A play that shows again, for example after a resume, keeps
    /// its line. `Null` gives an empty line and does not change the line of
    /// the previous play, so a stop between two plays does not make their
    /// lines equal.
    fn song_line_for_display_state(&mut self, state: &DisplayState) -> String {
        match state {
            DisplayState::Track {
                artist,
                title,
                play,
                ..
            } => {
                if let Some((current, line)) = &self.current_display_line
                    && current == play
                {
                    return line.clone();
                }
                let mut line = render_now_playing_line(artist, title, self.cli.strip_hyphens);
                if !self.previous_play_line.ends_with(PLAY_MARKER) {
                    line.push(PLAY_MARKER);
                }
                self.previous_play_line = line.clone();
                self.current_display_line = Some((*play, line.clone()));
                line
            }
            DisplayState::Null => String::new(),
        }
    }

    /// Writes `display.json` from the display state and the artwork of the
    /// latest row (ADR 0008 §The Producer Output).
    fn apply_display_output(&mut self) {
        let Some(display) = self.display.as_mut() else {
            return;
        };
        match self.coordinator.display_state() {
            DisplayState::Track {
                artist,
                title,
                album,
                play,
                ..
            } => {
                let Some((_, song_line)) = self
                    .current_display_line
                    .as_ref()
                    .filter(|(current_play, _)| current_play == &play)
                else {
                    return;
                };
                let song_line = song_line.clone();
                // ADR 0039: the display `play_id` is the `play_id` of the
                // drop file of this play. Since ADR 0014, a non-payable track
                // has a drop file with a `play_id` too, so it gets one here.
                // The show log of ADR 0017 joins the two by this value. The
                // publisher still pairs no `value` with a non-payable track,
                // because its dead block has no `play_id`.
                let play_id = self
                    .state
                    .current
                    .as_ref()
                    .map(|current| current.hist_id.to_string());
                let funding = self.state.current.as_ref().and_then(|current| {
                    funding_for_track(
                        current.payable,
                        &current.fresh_funding,
                        &current.file_funding,
                    )
                });
                let track = ShownTrack {
                    artist: &artist,
                    title: &title,
                    artwork: self.row_artwork.as_ref(),
                    song_line: &song_line,
                    play_id: play_id.as_deref(),
                    album: album.as_deref(),
                    pub_date: None,
                    funding,
                };
                write_display(display, Some(track));
            }
            DisplayState::Null => write_display(display, None),
        }
    }

    /// Sets the artwork of a new history row, only when the display output
    /// is on. Without it, the producer reads no more file data.
    fn set_row_artwork(&mut self, path: &Path, input: ArtworkInput) {
        if self.display.is_none() {
            return;
        }
        self.row_artwork = match input {
            ArtworkInput::File => file_artwork(path),
            ArtworkInput::V4v { image_tag, picture } => {
                artwork_from(image_tag.as_deref(), picture.as_deref())
            }
            ArtworkInput::Unreadable => None,
        };
        self.row_artwork_changed = true;
    }

    /// Gives a history row to the `Coordinator`, then does its actions and
    /// writes the song file from the display state.
    ///
    /// # Errors
    ///
    /// Returns an error when a file write fails.
    ///
    /// The artwork work comes after the payment actions, so an image
    /// reduction does not delay a drop file write.
    fn apply_row(&mut self, row: Row, track: &TrackRow, artwork: ArtworkInput) -> Result<()> {
        let display = DisplayTrack {
            artist: track.artist.clone(),
            title: track.title.clone(),
            album: track.album.clone(),
        };
        let actions = self.coordinator.history_row(row, display);
        self.perform(&actions)?;
        self.set_row_artwork(&track.path, artwork);
        self.apply_display_change()
    }

    fn send_state_request(&mut self) {
        let Some(writer) = self.connector_writer.as_mut() else {
            tracing::warn!("no connector device for the state request");
            return;
        };
        if let Err(error) = writer.write_all(&STATE_REQUEST) {
            tracing::warn!(%error, "state request failed");
        }
    }

    /// Writes the drop file for the present track, with `duration` as
    /// `duration_secs`.
    ///
    /// # Errors
    ///
    /// Returns an error when the render or the file write fails.
    fn write_current(&mut self, duration: Option<Duration>) -> Result<()> {
        let Some(current) = self.state.current.as_ref() else {
            return Ok(());
        };
        // ADR 0014: a non-payable track never carries a route. This stays
        // true also when `current.tags` holds a MusicIndex tag by mistake.
        // Only `payable` decides what `tags` reaches the renderer.
        let tags = if current.payable {
            mixxx_now_playing::tags::TrackTags {
                duration,
                ..current.tags.clone()
            }
        } else {
            mixxx_now_playing::tags::TrackTags {
                duration,
                ..Default::default()
            }
        };
        let show_value = if self.cli.format == cli::OutputFormat::Json {
            match self
                .config
                .show_value_file
                .as_deref()
                .map(read_show_value)
                .transpose()
            {
                Ok(show) => {
                    self.show_value_error = None;
                    show.flatten()
                }
                Err(error) => {
                    let message = format!("{error:#}");
                    if self.show_value_error.as_ref() != Some(&message) {
                        tracing::warn!("{message}");
                        self.show_value_error = Some(message);
                    }
                    None
                }
            }
        } else {
            None
        };
        let content = render_metadata_content(
            self.cli,
            TrackDisplay {
                artist: &current.artist,
                title: &current.title,
                album: current.album.as_deref(),
                feed_title: current.feed_title.as_deref(),
                play_id: Some(current.hist_id),
                tags: &tags,
            },
            current.routes_source,
            show_value.as_ref(),
        )?;
        self.metadata.set(Presence::Present(content))
    }

    fn process_track(&mut self, row: &TrackRow, now: Instant) -> Result<()> {
        if !is_v4v_track(&row.path, &self.config.v4v_root) {
            // ADR 0014: a non-V4V row is not payable, but it still plays.
            // The producer reads only its stream duration here. It never
            // reads a MusicIndex tag of this file. So it can never take a
            // route from it, also when the file holds one.
            // A file that the producer cannot read gives one warning here,
            // and no second read for the picture.
            let (duration, artwork) = match read_row_tags(&row.path, false) {
                Some((tags, _)) => (tags.duration, ArtworkInput::File),
                None => (None, ArtworkInput::Unreadable),
            };
            self.state.clear();
            self.set_non_payable_current(row, duration);
            return self.apply_row(
                Row::Other {
                    header_duration: duration,
                    expiry: self.make_expiry(now, duration),
                },
                row,
                artwork,
            );
        }

        // With the display output on, the one tag read of the row also
        // gives the picture. Both functions give the same tags.
        let (tags, picture) = match read_row_tags(&row.path, self.display.is_some()) {
            Some(read) => read,
            None => {
                // ADR 0014: a V4V row with tags the producer cannot read
                // follows the non-V4V path. It is not payable.
                self.state.clear();
                self.set_non_payable_current(row, None);
                return self.apply_row(
                    Row::Other {
                        header_duration: None,
                        expiry: self.make_expiry(now, None),
                    },
                    row,
                    ArtworkInput::Unreadable,
                );
            }
        };
        let artwork = ArtworkInput::V4v {
            image_tag: tags.musicindex_value("Image").map(str::to_owned),
            picture,
        };
        // The expiry keeps its source in both modes. The `Coordinator`
        // enforces it only in the history-only mode.
        let expiry = self.make_expiry(now, tags.duration);
        let header_duration = tags.duration;
        let file_funding = tags
            .tags
            .iter()
            .find(|tag| tag.key == "WPAY")
            .map(|tag| file_funding(&tag.value))
            .unwrap_or_default();
        self.state.current = Some(CurrentTrack {
            hist_id: row.hist_id,
            artist: row.artist.clone(),
            title: row.title.clone(),
            album: row.album.clone(),
            tags,
            routes_source: ValueRoutesSource::EmbeddedId3,
            payable: true,
            file_funding,
            fresh_funding: Vec::new(),
            feed_title: None,
        });
        self.apply_row(
            Row::V4v {
                header_duration,
                expiry,
            },
            row,
            artwork,
        )?;
        if let Some(current) = self.state.current.as_ref() {
            match self.resolver.request(row.hist_id, &current.tags) {
                RouteRequestStatus::Spawned => self.state.pending_route_lookup = true,
                RouteRequestStatus::Cached(result) => self.apply_value_route_result(result)?,
                RouteRequestStatus::Disabled | RouteRequestStatus::NoLookupKey => {}
            }
        }
        Ok(())
    }

    /// Gives the ADR 0029 expiry for a row, by `--expiry`.
    fn make_expiry(&self, now: Instant, duration: Option<Duration>) -> Expiry {
        match self.cli.expiry {
            cli::ExpiryMode::Duration => {
                Expiry::duration(now, duration, self.cli.expiry_slack, self.cli.expiry_max)
            }
            cli::ExpiryMode::None => Expiry::none(),
        }
    }

    /// Stores the state of a row that is not payable: a non-V4V track, or a
    /// V4V track with tags the producer could not read (ADR 0014). Its tags
    /// are always empty, so `write_current` can never take a route from it.
    fn set_non_payable_current(&mut self, row: &TrackRow, duration: Option<Duration>) {
        self.state.current = Some(CurrentTrack {
            hist_id: row.hist_id,
            artist: row.artist.clone(),
            title: row.title.clone(),
            album: row.album.clone(),
            tags: mixxx_now_playing::tags::TrackTags {
                duration,
                ..Default::default()
            },
            routes_source: ValueRoutesSource::EmbeddedId3,
            payable: false,
            file_funding: Vec::new(),
            fresh_funding: Vec::new(),
            feed_title: None,
        });
    }

    fn apply_completed_value_routes(&mut self) -> Result<()> {
        for result in self.resolver.drain() {
            self.apply_value_route_result(result)?;
        }
        Ok(())
    }

    fn wait_for_once_route_resolution(&mut self) -> Result<()> {
        if !self.state.pending_route_lookup {
            return Ok(());
        }

        let deadline = Instant::now()
            .checked_add(self.cli.api_timeout)
            .unwrap_or_else(Instant::now);
        while Instant::now() < deadline {
            let results = self.resolver.drain();
            if !results.is_empty() {
                for result in results {
                    self.apply_value_route_result(result)?;
                }
                return Ok(());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    fn apply_value_route_result(&mut self, result: ResolvedRouteResult) -> Result<()> {
        let Some(current) = self.state.current.as_mut() else {
            return Ok(());
        };
        if !result_matches_current(&result, current.hist_id) {
            return Ok(());
        }
        self.state.pending_route_lookup = false;
        current.fresh_funding.clone_from(&result.resolution.funding);
        // ADR 0054: a new feed title also writes the drop file again.
        let new_title = current.feed_title != result.resolution.feed_title;
        current.feed_title.clone_from(&result.resolution.feed_title);
        if result.resolution.source == ValueRoutesSource::MusicIndexApi {
            // Keep the result, so a resume writes it. The coordinator allows
            // the write only while the drop file is present.
            current.tags = apply_resolution_to_tags(&current.tags, &result.resolution);
            current.routes_source = result.resolution.source;
        }
        if (result.resolution.source == ValueRoutesSource::MusicIndexApi || new_title)
            && let Some(action) = self.coordinator.api_result()
        {
            self.perform(&[action])?;
        }
        self.apply_display_output();
        Ok(())
    }
}

fn ensure_output_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("create output directory {}", parent.display()))?;
    }
    Ok(())
}

/// Installs shutdown handling and returns the flag plus a wake-up channel.
///
/// The returned sender lets another thread end the sleep of the poll loop.
///
/// Two mechanisms with distinct jobs. `flag::register` records that a signal
/// arrived, from an async-signal-safe handler. The forwarding thread exists
/// purely so the poll loop's sleep can be cut short: `thread::sleep` restarts
/// itself after `EINTR`, so a signal alone does not shorten it, and sleeping in
/// short slices to compensate meant tens of pointless wake-ups a second.
#[cfg(unix)]
fn install_signal_flags() -> Result<(Arc<AtomicBool>, mpsc::Receiver<()>, mpsc::Sender<()>)> {
    let terminated = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(SIGTERM, Arc::clone(&terminated))?;
    signal_hook::flag::register(SIGINT, Arc::clone(&terminated))?;

    let (sender, receiver) = mpsc::channel();
    let signal_sender = sender.clone();
    let mut signals = Signals::new([SIGTERM, SIGINT]).context("watch shutdown signals")?;
    thread::Builder::new()
        .name("shutdown-signal".to_owned())
        .spawn(move || {
            for _signal in signals.forever() {
                if signal_sender.send(()).is_err() {
                    break;
                }
            }
        })
        .context("spawn shutdown signal thread")?;

    Ok((terminated, receiver, sender))
}

/// Returns the shutdown flag plus a wake-up channel, with no stop handler.
///
/// Off Unix no signal sets the flag. The Windows stop path waits for the
/// Windows service decision, so a stop ends the process without cleanup.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn install_signal_flags() -> Result<(Arc<AtomicBool>, mpsc::Receiver<()>, mpsc::Sender<()>)> {
    let (sender, receiver) = mpsc::channel();
    Ok((Arc::new(AtomicBool::new(false)), receiver, sender))
}

/// How long a liveness result stays good before /proc is scanned again.
///
/// The poll interval governs how quickly a *track* change is noticed; noticing
/// that Mixxx itself exited a fraction of a second later costs nothing, and the
/// scan is by far the most expensive thing in an otherwise idle loop.
const LIVENESS_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// Caches the answer to "is Mixxx still running" for a short interval.
#[derive(Debug)]
struct MixxxLiveness {
    interval: Duration,
    last_checked: Option<Instant>,
    last_result: MixxxProcess,
}

impl MixxxLiveness {
    fn new(interval: Duration) -> Self {
        Self {
            interval,
            last_checked: None,
            last_result: MixxxProcess::Unknown,
        }
    }

    /// Reports `false` only when the check proves that Mixxx is gone.
    ///
    /// An unknown result keeps the producer in operation. Without proof,
    /// an exit would remove the now-playing files under a live show.
    fn is_running(&mut self, now: Instant) -> bool {
        let due = match self.last_checked {
            Some(last) => now.duration_since(last) >= self.interval,
            None => true,
        };
        if due {
            self.last_result = mixxx_process_state();
            self.last_checked = Some(now);
        }
        self.last_result != MixxxProcess::Absent
    }
}

/// The result of one check for a Mixxx process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixxxProcess {
    /// A process other than this one has "mixxx" in its name.
    Running,
    /// The process list was read and no process matches.
    Absent,
    /// The process list cannot be read on this platform or at this time.
    Unknown,
}

/// Finds whether any process other than this one looks like Mixxx.
///
/// On Linux, reads `/proc` directly rather than shelling out to `pgrep`. The
/// matching rule is deliberately the same as the bash script's `pgrep -i
/// mixxx`: a case-insensitive substring match against the process name.
/// Spawning `pgrep` twice a second cost more than everything else in the loop
/// combined. Other platforms have no `/proc`, so the result is unknown.
fn mixxx_process_state() -> MixxxProcess {
    if cfg!(target_os = "linux") {
        scan_proc_for_mixxx(Path::new("/proc"), process::id())
    } else {
        MixxxProcess::Unknown
    }
}

/// Scans a `/proc` layout at `proc_root` for a Mixxx process.
///
/// A root that cannot be read gives `Unknown`. The entry of `current_pid` is
/// skipped, so this producer never matches itself.
fn scan_proc_for_mixxx(proc_root: &Path, current_pid: u32) -> MixxxProcess {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return MixxxProcess::Unknown;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse::<u32>().ok()) else {
            continue;
        };
        if pid == current_pid {
            continue;
        }
        let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        if comm.trim().to_ascii_lowercase().contains("mixxx") {
            return MixxxProcess::Running;
        }
    }
    MixxxProcess::Absent
}

/// Waits out one poll interval, returning immediately once a signal arrives.
///
/// One blocking wait per poll rather than a slice loop, and shutdown is prompt
/// because the signal thread sends on this channel rather than relying on the
/// sleep being interrupted.
fn sleep_interruptibly(duration: Duration, wakeup: &mpsc::Receiver<()>) {
    match wakeup.recv_timeout(duration) {
        // Signalled, or the sender is gone: either way stop waiting. The caller
        // re-checks the shutdown flag.
        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {}
        Err(mpsc::RecvTimeoutError::Timeout) => {}
    }
}

/// Guards the metadata (drop) file and the song file at every exit from the
/// main loop. An exit can be a normal end, a signal, or an error that `?`
/// propagates before `run` reaches its own cleanup lines.
///
/// `drop` removes the metadata file. That behavior does not change. `drop`
/// also writes the song file with no text, unless the file already holds no
/// text (AGENTS.md §6). See ADR 0008 §The Song File For `butt`.
///
/// With `--display-dir`, `drop` also writes the display state `null`,
/// unless `display.json` already holds it (ADR 0008 §The Display State).
#[derive(Debug)]
struct ShutdownCleanup {
    metadata_path: PathBuf,
    song_output: Rc<RefCell<OutputFile>>,
    display_dir: Option<PathBuf>,
}

impl ShutdownCleanup {
    fn new(
        metadata_path: PathBuf,
        song_output: Rc<RefCell<OutputFile>>,
        display_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            metadata_path,
            song_output,
            display_dir,
        }
    }
}

impl Drop for ShutdownCleanup {
    fn drop(&mut self) {
        let _ = remove_file_if_exists(&self.metadata_path);
        let _ = self
            .song_output
            .borrow_mut()
            .set(Presence::Present(String::new()));
        if let Some(dir) = self.display_dir.as_deref() {
            let _ = write_null_at_exit(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn fake_proc(entries: &[(&str, &str)]) -> Result<tempfile::TempDir> {
        let root = tempfile::tempdir()?;
        for (pid, comm) in entries {
            let dir = root.path().join(pid);
            fs::create_dir(&dir)?;
            fs::write(dir.join("comm"), format!("{comm}\n"))?;
        }
        Ok(root)
    }

    #[test]
    fn proc_scan_finds_mixxx_by_a_case_insensitive_name() -> Result<()> {
        let root = fake_proc(&[("10", "bash"), ("11", "Mixxx")])?;
        assert_eq!(scan_proc_for_mixxx(root.path(), 99), MixxxProcess::Running);
        Ok(())
    }

    #[test]
    fn proc_scan_without_mixxx_is_absent_and_skips_this_process() -> Result<()> {
        let root = fake_proc(&[
            ("10", "bash"),
            ("99", "mixxx-now-playing"),
            ("self", "mixxx"),
        ])?;
        assert_eq!(scan_proc_for_mixxx(root.path(), 99), MixxxProcess::Absent);
        Ok(())
    }

    #[test]
    fn proc_scan_without_a_readable_root_is_unknown() -> Result<()> {
        let root = tempfile::tempdir()?;
        let missing = root.path().join("proc");
        assert_eq!(scan_proc_for_mixxx(&missing, 99), MixxxProcess::Unknown);
        Ok(())
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn process_state_off_linux_is_unknown() {
        assert_eq!(mixxx_process_state(), MixxxProcess::Unknown);
    }

    #[test]
    fn an_unknown_process_state_keeps_the_producer_running() {
        let mut liveness = MixxxLiveness::new(Duration::from_secs(3600));
        let now = Instant::now();
        liveness.last_checked = Some(now);
        liveness.last_result = MixxxProcess::Unknown;
        assert!(liveness.is_running(now));
        liveness.last_result = MixxxProcess::Running;
        assert!(liveness.is_running(now));
        liveness.last_result = MixxxProcess::Absent;
        assert!(!liveness.is_running(now));
    }

    #[test]
    fn show_value_changes_apply_at_each_render_and_errors_warn_once() -> Result<()> {
        use mixxx_now_playing::tags::{TagText, TrackTags};
        use std::sync::Mutex;

        #[derive(Clone)]
        struct LogWriter(Arc<Mutex<Vec<u8>>>);
        impl Write for LogWriter {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        let writer = LogWriter(Arc::clone(&log));
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        let temp = tempfile::tempdir()?;
        let db_file = temp.path().join("mixxx.sqlite");
        rusqlite::Connection::open(&db_file)?.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY, location TEXT);
             CREATE TABLE library (id INTEGER PRIMARY KEY, artist TEXT, title TEXT, album TEXT, location INTEGER);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, hidden INTEGER);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, pl_datetime_added TEXT);",
        )?;
        let show_path = temp.path().join("show-value.json");
        let config = config::ResolvedConfig {
            db_file,
            txt_file: temp.path().join("now-playing.txt"),
            id3_file: temp.path().join("metadata.json"),
            v4v_root: temp.path().join("V4Vmusic"),
            musicindex_endpoint: "https://example.test".to_owned(),
            target: "default".to_owned(),
            display_dir: None,
            show_value_file: Some(show_path.clone()),
        };
        let cli = cli::Cli {
            no_api: true,
            format: cli::OutputFormat::Json,
            ..Default::default()
        };
        let mut runtime = Runtime::new(&cli, &config, false)?;
        runtime.state.current = Some(CurrentTrack {
            hist_id: 42,
            artist: "Artist".to_owned(),
            title: "Title".to_owned(),
            album: None,
            tags: TrackTags {
                musicindex: vec![
                    TagText::new("Feed Guid", "feed"),
                    TagText::new("Track Guid", "track"),
                    TagText::new("Value Routes", r#"[{"split":50},{"split":50}]"#),
                ],
                ..Default::default()
            },
            routes_source: ValueRoutesSource::EmbeddedId3,
            payable: true,
            file_funding: Vec::new(),
            fresh_funding: Vec::new(),
            feed_title: None,
        });
        runtime.write_current(None)?;
        let original = fs::read(&config.id3_file)?;
        for (percentage, expected) in [(90, vec![45.0, 45.0, 10.0]), (80, vec![40.0, 40.0, 20.0])] {
            fs::write(
                &show_path,
                format!(
                    r#"{{"schema":"musicindex.showvalue/1","remote_percentage":{percentage},"value_routes":[{{"split":100}}]}}"#
                ),
            )?;
            runtime.write_current(None)?;
            let value: serde_json::Value = serde_json::from_slice(&fs::read(&config.id3_file)?)?;
            assert_eq!(
                value["value_routes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|route| route["split"].as_f64().unwrap())
                    .collect::<Vec<_>>(),
                expected,
            );
        }
        fs::write(&show_path, "{")?;
        runtime.write_current(None)?;
        runtime.write_current(None)?;
        assert_eq!(fs::read(&config.id3_file)?, original);
        let warnings = || {
            String::from_utf8(log.lock().unwrap().clone())
                .unwrap()
                .matches("ADR 0052 R-SHOW-1:")
                .count()
        };
        assert_eq!(warnings(), 1);
        fs::write(&show_path, "[]")?;
        runtime.write_current(None)?;
        assert_eq!(warnings(), 2);
        fs::remove_file(&show_path)?;
        runtime.write_current(None)?;
        assert_eq!(runtime.show_value_error, None);
        assert_eq!(fs::read(&config.id3_file)?, original);
        fs::write(&show_path, "[]")?;
        runtime.write_current(None)?;
        assert_eq!(warnings(), 3);
        fs::write(
            &show_path,
            r#"{"schema":"musicindex.showvalue/1","remote_percentage":90,"value_routes":[]}"#,
        )?;
        runtime.write_current(None)?;
        assert_eq!(runtime.show_value_error, None);
        fs::write(&show_path, "[]")?;
        runtime.write_current(None)?;
        assert_eq!(warnings(), 4);
        Ok(())
    }

    #[test]
    fn artwork_only_change_keeps_display_song_line_adr_0046() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let db_file = temp.path().join("mixxx.sqlite");
        let connection = rusqlite::Connection::open(&db_file)?;
        connection.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY, location TEXT);
             CREATE TABLE library (id INTEGER PRIMARY KEY, artist TEXT, title TEXT, album TEXT, location INTEGER);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, hidden INTEGER);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, pl_datetime_added TEXT);",
        )?;
        drop(connection);

        let display_dir = temp.path().join("display");
        fs::create_dir_all(&display_dir)?;
        let cli = cli::Cli {
            no_api: true,
            ..cli::Cli::default()
        };
        let config = config::ResolvedConfig {
            db_file,
            txt_file: temp.path().join("now-playing.txt"),
            id3_file: temp.path().join("metadata.txt"),
            v4v_root: temp.path().join("V4Vmusic"),
            musicindex_endpoint: "https://example.test".to_owned(),
            target: "default".to_owned(),
            display_dir: Some(display_dir.clone()),
            show_value_file: None,
        };
        let mut runtime = Runtime::new(&cli, &config, false)?;
        runtime.coordinator.history_row(
            Row::Other {
                header_duration: None,
                expiry: Expiry::none(),
            },
            DisplayTrack {
                artist: "Marker Artist".to_owned(),
                title: "Marker Title".to_owned(),
                album: None,
            },
        );
        runtime.apply_display_change()?;
        let song_line = fs::read(&config.txt_file)?;

        let playing = runtime.coordinator.display_state();
        let stopped_line = runtime.song_line_for_display_state(&DisplayState::Null);
        assert_eq!(
            stopped_line, "",
            "ADR 0046 requires a stopped play to write an empty line"
        );
        assert_eq!(
            runtime.song_line_for_display_state(&playing).as_bytes(),
            song_line,
            "ADR 0046 requires a resumed play to keep its cached song line"
        );

        runtime.row_artwork_changed = true;
        runtime.apply_display_change()?;

        assert_eq!(
            fs::read(&config.txt_file)?,
            song_line,
            "ADR 0046 requires an artwork-only update to keep the song line"
        );
        let display: serde_json::Value =
            serde_json::from_slice(&fs::read(display_dir.join("display.json"))?)?;
        assert_eq!(
            display["track"]["song_line"].as_str().map(str::as_bytes),
            Some(song_line.as_slice()),
            "ADR 0046 requires an artwork-only update to keep display.json song_line"
        );
        Ok(())
    }

    #[test]
    fn a_stop_between_two_plays_keeps_their_lines_different_adr_0046() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let cli = cli::Cli {
            no_api: true,
            ..cli::Cli::default()
        };
        let db_file = temp.path().join("mixxx.sqlite");
        rusqlite::Connection::open(&db_file)?.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY, location TEXT);
             CREATE TABLE library (id INTEGER PRIMARY KEY, artist TEXT, title TEXT, album TEXT, location INTEGER);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, hidden INTEGER);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, pl_datetime_added TEXT);",
        )?;
        let config = config::ResolvedConfig {
            db_file,
            txt_file: temp.path().join("now-playing.txt"),
            id3_file: temp.path().join("metadata.txt"),
            v4v_root: temp.path().join("V4Vmusic"),
            musicindex_endpoint: "https://example.test".to_owned(),
            target: "default".to_owned(),
            display_dir: None,
            show_value_file: None,
        };
        let mut runtime = Runtime::new(&cli, &config, false)?;
        let play = |play: u64| DisplayState::Track {
            artist: "Same Artist".to_owned(),
            title: "Same Title".to_owned(),
            v4v: false,
            album: None,
            play,
        };

        let first = runtime.song_line_for_display_state(&play(1));
        let stopped = runtime.song_line_for_display_state(&DisplayState::Null);
        let second = runtime.song_line_for_display_state(&play(2));
        let stopped_again = runtime.song_line_for_display_state(&DisplayState::Null);
        let third = runtime.song_line_for_display_state(&play(3));

        assert_eq!(stopped, "", "ADR 0046: a stop writes an empty line");
        assert_eq!(stopped_again, "", "ADR 0046: a stop writes an empty line");
        assert_ne!(
            first, second,
            "ADR 0046 §The Play Marker: a stop between two plays must not make their lines equal"
        );
        assert_ne!(
            second, third,
            "ADR 0046 §The Play Marker: a stop between two plays must not make their lines equal"
        );
        assert_eq!(
            first.ends_with(PLAY_MARKER),
            third.ends_with(PLAY_MARKER),
            "ADR 0046 §The Play Marker: the marker changes at each play"
        );
        Ok(())
    }

    #[test]
    fn shutdown_cleanup_writes_null_display() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let display_dir = temp.path().join("display");
        fs::create_dir_all(&display_dir)?;
        fs::write(
            display_dir.join("display.json"),
            r#"{"schema": "musicindex.display/2", "track": {"artist": "A", "title": "T", "artwork": null, "song_line": "A - T", "play_id": "1"}}"#,
        )?;

        drop(ShutdownCleanup::new(
            temp.path().join("metadata.txt"),
            Rc::new(RefCell::new(OutputFile::with_whole_second_steps(
                temp.path().join("now-playing.txt"),
            ))),
            Some(display_dir.clone()),
        ));

        let display: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(display_dir.join("display.json"))?)?;
        assert_eq!(
            display,
            serde_json::json!({"schema": "musicindex.display/3", "track": null})
        );
        Ok(())
    }

    #[test]
    fn stop_then_play_writes_distinct_song_file_seconds() -> Result<()> {
        let temp = tempfile::TempDir::new()?;
        let db_file = temp.path().join("mixxx.sqlite");
        rusqlite::Connection::open(&db_file)?.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY, location TEXT);
             CREATE TABLE library (id INTEGER PRIMARY KEY, artist TEXT, title TEXT, album TEXT, location INTEGER);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, hidden INTEGER);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, pl_datetime_added TEXT);",
        )?;
        let cli = cli::Cli {
            no_api: true,
            ..cli::Cli::default()
        };
        let config = config::ResolvedConfig {
            db_file,
            txt_file: temp.path().join("now-playing.txt"),
            id3_file: temp.path().join("metadata.txt"),
            v4v_root: temp.path().join("V4Vmusic"),
            musicindex_endpoint: "https://example.test".to_owned(),
            target: "default".to_owned(),
            display_dir: None,
            show_value_file: None,
        };
        let runtime = Runtime::new(&cli, &config, false)?;
        runtime
            .now_playing
            .borrow_mut()
            .set(Presence::Present(String::new()))?;
        let stopped_mtime = fs::metadata(&config.txt_file)?.modified()?;

        runtime
            .now_playing
            .borrow_mut()
            .set(Presence::Present("Artist - Title".to_owned()))?;
        let playing_mtime = fs::metadata(&config.txt_file)?.modified()?;

        assert!(
            playing_mtime.duration_since(UNIX_EPOCH)?.as_secs()
                > stopped_mtime.duration_since(UNIX_EPOCH)?.as_secs(),
            "ADR 0008 §The Song File For `butt` requires the next play after Null to get a new whole second"
        );
        Ok(())
    }
}
