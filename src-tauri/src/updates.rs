//! Updates, on the release channel picked in Settings (`Prefs::channel`).
//!
//! - **Stable** reads the manifest on the newest release, the one GitHub calls "latest", which is
//!   never a pre-release: `latest.json` for the installed copy (the endpoint in `tauri.conf.json`)
//!   and `latest-portable.json` for the portable one (`portable.rs`).
//! - **Experimental** also takes experimental versions: pre-releases tagged `vX.Y.Z-experimental.N`.
//!   GitHub has no "latest" address that counts those, so it lists the releases and reads the
//!   manifest on the newest by version, stable or experimental.
//!
//! Neither goes back to an older version: a copy on an experimental version that's switched to
//! Stable keeps it until a newer stable version is out (`0.7.0` is newer than `0.7.0-experimental.2`).
//! Either way the update is checked against hrtz's signing key before it's used.
//!
//! `Updates` runs it with or without the window: checked a little after hrtz starts and every 6
//! hours after, a newer version downloaded in the background and held for the restart. The sidebar
//! shows its state (`update-state`), and so does the tray once a version is ready.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::portable;

/// Which versions hrtz updates to.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Experimental,
}

/// hrtz's published releases, newest first, pre-releases too (drafts are only listed to the repo's
/// maintainers). Twenty reach well past the newest stable one.
const RELEASES_URL: &str = "https://api.github.com/repos/azaek/hrtz/releases?per_page=20";

/// The pre-release label an experimental version's tag carries: `v0.7.0-experimental.1`.
const EXPERIMENTAL: &str = "experimental.";

/// One release, as GitHub lists it.
#[derive(Deserialize)]
pub struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// A release's version, from its tag: stable (`v0.6.1`) or experimental (`v0.7.0-experimental.1`).
/// Any other tag isn't a version hrtz updates to.
fn version_of(tag: &str) -> Option<semver::Version> {
    let version = semver::Version::parse(tag.strip_prefix('v')?).ok()?;
    (version.pre.is_empty() || version.pre.as_str().starts_with(EXPERIMENTAL)).then_some(version)
}

/// The address of `manifest` on the newest release that has one, by version.
pub fn newest_manifest(releases: &[Release], manifest: &str) -> Option<String> {
    releases
        .iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let asset = r.assets.iter().find(|a| a.name == manifest)?;
            Some((version_of(&r.tag_name)?, &asset.browser_download_url))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, url)| url.clone())
}

/// The release list's address. A dev build can be pointed at a test list with `HRTZ_RELEASES`.
fn releases_url() -> String {
    std::env::var("HRTZ_RELEASES").ok().filter(|_| cfg!(debug_assertions)).unwrap_or_else(|| RELEASES_URL.to_string())
}

/// hrtz's releases, as GitHub lists them.
async fn releases() -> Result<Vec<Release>> {
    // The TLS the updater plugin sets up for itself, before its own requests.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::Client::builder().user_agent("hrtz").timeout(Duration::from_secs(30)).build()?;
    let response =
        client.get(releases_url()).header("Accept", "application/vnd.github+json").send().await?.error_for_status()?;
    Ok(response.json().await?)
}

/// The newer version on `channel`, if there is one, for this copy (installed or portable).
pub async fn check(app: &AppHandle, channel: Channel) -> Result<Option<Update>> {
    let manifest = match channel {
        Channel::Stable if portable::PORTABLE => Some(portable::manifest_url()),
        // The endpoint in tauri.conf.json.
        Channel::Stable => None,
        Channel::Experimental => {
            let name = if portable::PORTABLE { "latest-portable.json" } else { "latest.json" };
            let found = newest_manifest(&releases().await.context("list hrtz's releases")?, name);
            Some(found.ok_or_else(|| anyhow!("no release has {name}"))?)
        }
    };
    let mut builder = app.updater_builder();
    if let Some(url) = manifest {
        builder = builder.endpoints(vec![Url::parse(&url)?])?;
    }
    if portable::PORTABLE {
        builder = builder.target(portable::TARGET);
    }
    Ok(builder.build()?.check().await?)
}

/// The first check, after hrtz starts, and the time between checks after.
pub const FIRST: Duration = Duration::from_secs(5);
pub const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// How long "Up to date" or "Couldn't check" stays after a check someone asked for.
const SAY: Duration = Duration::from_secs(4);
/// The download's progress goes out at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// What the sidebar shows of updates.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    Current,
    Failed {
        reason: String,
    },
    /// `total` is None until the size is known.
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    /// Downloaded, waiting for the restart that installs it.
    Ready {
        version: String,
    },
    Installing {
        version: String,
    },
}

/// The newer version hrtz found, its verified bytes once downloaded, and what the sidebar shows.
#[derive(Default)]
pub struct Updates {
    state: Mutex<UpdateState>,
    update: Mutex<Option<Update>>,
    bytes: Mutex<Option<Vec<u8>>>,
    /// A check or a download is under way.
    busy: AtomicBool,
    /// Counts the states set, so "Up to date" going back to idle never undoes a newer one.
    said: AtomicU64,
}

impl Updates {
    pub fn state(&self) -> UpdateState {
        self.state.lock().clone()
    }

    fn set(&self, app: &AppHandle, s: UpdateState) {
        self.said.fetch_add(1, Ordering::SeqCst);
        *self.state.lock() = s.clone();
        let _ = app.emit("update-state", s);
    }

    /// Shows a result for a few seconds, then the sidebar's button goes back to "Check for updates".
    fn say(&self, app: &AppHandle, s: UpdateState) {
        self.set(app, s);
        let said = self.said.load(Ordering::SeqCst);
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SAY);
            let updates = app.state::<Updates>();
            if updates.said.load(Ordering::SeqCst) == said {
                updates.set(&app, UpdateState::Idle);
            }
        });
    }

    /// Checks `channel` and downloads a newer version. `asked`: someone pressed Check for updates,
    /// so the result shows, a failure too; a check nobody asked for stays quiet. The version, once
    /// it's downloaded.
    pub async fn run(&self, app: &AppHandle, channel: Channel, asked: bool) -> Option<String> {
        // One at a time, and none once a version is found.
        if self.busy.swap(true, Ordering::SeqCst) {
            return None;
        }
        let ready = if self.update.lock().is_some() { None } else { self.find(app, channel, asked).await };
        self.busy.store(false, Ordering::SeqCst);
        ready
    }

    async fn find(&self, app: &AppHandle, channel: Channel, asked: bool) -> Option<String> {
        if asked {
            self.set(app, UpdateState::Checking);
        }
        let update = match check(app, channel).await {
            Ok(Some(update)) => update,
            Ok(None) => {
                if asked {
                    self.say(app, UpdateState::Current);
                }
                return None;
            }
            Err(e) => {
                self.failed(app, asked, format!("{e:#}"));
                return None;
            }
        };
        let version = update.version.clone();
        *self.update.lock() = Some(update.clone());
        self.set(app, UpdateState::Downloading { version: version.clone(), received: 0, total: None });
        let (mut received, mut last) = (0u64, Instant::now());
        let bytes = update
            .download(
                |chunk, total| {
                    received += chunk as u64;
                    if last.elapsed() >= PROGRESS_EVERY {
                        last = Instant::now();
                        self.set(app, UpdateState::Downloading { version: version.clone(), received, total });
                    }
                },
                || {},
            )
            .await;
        match bytes {
            Ok(bytes) => {
                *self.bytes.lock() = Some(bytes);
                self.set(app, UpdateState::Ready { version: version.clone() });
                Some(version)
            }
            Err(e) => {
                *self.update.lock() = None;
                self.failed(app, asked, e.to_string());
                None
            }
        }
    }

    fn failed(&self, app: &AppHandle, asked: bool, reason: String) {
        if asked {
            self.say(app, UpdateState::Failed { reason });
        } else {
            self.set(app, UpdateState::Idle);
        }
    }

    /// Lets go of a version found on the other channel, after the channel changed. False while one
    /// is being checked or downloaded, which is kept.
    pub fn let_go(&self, app: &AppHandle) -> bool {
        if self.busy.load(Ordering::SeqCst) {
            return false;
        }
        *self.update.lock() = None;
        *self.bytes.lock() = None;
        self.set(app, UpdateState::Idle);
        true
    }

    /// The downloaded version, taken to install it; `put_back` after a failure keeps it for
    /// another try.
    pub fn take(&self, app: &AppHandle) -> Option<(Update, Vec<u8>)> {
        let update = self.update.lock().clone()?;
        let bytes = self.bytes.lock().take()?;
        self.set(app, UpdateState::Installing { version: update.version.clone() });
        Some((update, bytes))
    }

    pub fn put_back(&self, app: &AppHandle, update: &Update, bytes: Vec<u8>) {
        *self.bytes.lock() = Some(bytes);
        self.set(app, UpdateState::Ready { version: update.version.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, draft: bool, assets: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            draft,
            assets: assets
                .iter()
                .map(|name| Asset { name: (*name).into(), browser_download_url: format!("{tag}/{name}") })
                .collect(),
        }
    }

    #[test]
    fn experimental_takes_the_newest_version_stable_or_not() {
        let both = ["latest.json", "latest-portable.json"];
        let releases = [
            release("v0.6.2", false, &both),
            release("v0.7.0-experimental.2", false, &both),
            release("v0.7.0-experimental.10", false, &both),
            release("v0.6.1", false, &both),
        ];
        // By version, not by the list's order, and 10 after 2.
        assert_eq!(newest_manifest(&releases, "latest.json").as_deref(), Some("v0.7.0-experimental.10/latest.json"));
        // A stable version is newer than its own experimental ones.
        let out = [release("v0.7.0", false, &both), release("v0.7.0-experimental.10", false, &both)];
        assert_eq!(newest_manifest(&out, "latest-portable.json").as_deref(), Some("v0.7.0/latest-portable.json"));
    }

    #[test]
    fn only_published_versions_with_the_manifest_count() {
        let releases = [
            // Not published yet.
            release("v0.8.0", true, &["latest.json"]),
            // Not a version hrtz updates to.
            release("v0.9.0-beta.1", false, &["latest.json"]),
            release("nightly", false, &["latest.json"]),
            // From before the portable copy: no portable manifest.
            release("v0.7.0", false, &["latest.json"]),
            release("v0.6.1", false, &["latest.json", "latest-portable.json"]),
        ];
        assert_eq!(newest_manifest(&releases, "latest.json").as_deref(), Some("v0.7.0/latest.json"));
        assert_eq!(newest_manifest(&releases, "latest-portable.json").as_deref(), Some("v0.6.1/latest-portable.json"));
        assert_eq!(newest_manifest(&[], "latest.json"), None);
    }

    #[test]
    fn github_s_list_reads_as_releases() {
        let json = r#"[{"tag_name":"v0.7.0-experimental.1","draft":false,"prerelease":true,
            "assets":[{"name":"latest.json","browser_download_url":"https://example.com/latest.json","size":1981}]}]"#;
        let releases: Vec<Release> = serde_json::from_str(json).unwrap();
        assert_eq!(newest_manifest(&releases, "latest.json").as_deref(), Some("https://example.com/latest.json"));
    }

    /// Asks GitHub for hrtz's releases, as an experimental check does: over the network, so only
    /// by hand (`cargo test --lib github_lists -- --ignored`).
    #[test]
    #[ignore]
    fn github_lists_hrtz_s_releases() {
        let releases = tauri::async_runtime::block_on(releases()).unwrap();
        for name in ["latest.json", "latest-portable.json"] {
            let url = newest_manifest(&releases, name).unwrap();
            assert!(
                url.starts_with("https://github.com/azaek/hrtz/releases/download/v") && url.ends_with(name),
                "{url}"
            );
        }
    }

    #[test]
    fn the_channel_is_kept_by_name() {
        assert_eq!(serde_json::to_string(&Channel::Experimental).unwrap(), r#""experimental""#);
        assert_eq!(serde_json::from_str::<Channel>(r#""stable""#).unwrap(), Channel::Stable);
    }

    #[test]
    fn the_state_reads_as_the_sidebars() {
        let json = |s: UpdateState| serde_json::to_string(&s).unwrap();
        assert_eq!(json(UpdateState::Idle), r#"{"status":"idle"}"#);
        assert_eq!(json(UpdateState::Failed { reason: "offline".into() }), r#"{"status":"failed","reason":"offline"}"#);
        assert_eq!(
            json(UpdateState::Downloading { version: "0.7.0".into(), received: 4, total: None }),
            r#"{"status":"downloading","version":"0.7.0","received":4,"total":null}"#
        );
        assert_eq!(json(UpdateState::Ready { version: "0.7.0".into() }), r#"{"status":"ready","version":"0.7.0"}"#);
    }
}
