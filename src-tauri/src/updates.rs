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

use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Url};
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

/// A newer version: found by `check`, then its verified bytes once downloaded.
#[derive(Default)]
pub struct Pending {
    pub update: Mutex<Option<Update>>,
    pub bytes: Mutex<Option<Vec<u8>>>,
}

/// The download's progress, shaped as the updater plugin's own events.
#[derive(Serialize, Clone)]
#[serde(tag = "event", content = "data")]
pub enum DownloadEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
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
    fn download_events_read_as_the_plugins() {
        let json = |e: DownloadEvent| serde_json::to_string(&e).unwrap();
        assert_eq!(
            json(DownloadEvent::Started { content_length: Some(9) }),
            r#"{"event":"Started","data":{"contentLength":9}}"#
        );
        assert_eq!(
            json(DownloadEvent::Progress { chunk_length: 4 }),
            r#"{"event":"Progress","data":{"chunkLength":4}}"#
        );
        assert_eq!(json(DownloadEvent::Finished), r#"{"event":"Finished"}"#);
    }
}
