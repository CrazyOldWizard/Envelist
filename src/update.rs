//! Opt-in update checks against the project's public GitHub releases.
//!
//! Nothing runs on its own: the caller asks for a check from Preferences, and
//! the request happens on a worker thread so the window never blocks. Windows
//! builds can also download and replace the standalone executable; that code
//! lives in the Windows-only `windows` submodule.

use std::time::Duration;

use serde::Deserialize;

#[cfg(windows)]
pub mod windows;

pub const RELEASES_URL: &str = "https://github.com/CrazyOldWizard/envelist/releases/latest";
const API: &str = "https://api.github.com/repos/CrazyOldWizard/envelist/releases/latest";
const WINDOWS_DOWNLOAD_ROOT: &str = "https://github.com/CrazyOldWizard/Envelist/releases/download/";

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    /// No check has run yet in this session.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        url: String,
        /// The standalone Windows x64 executable, when this release has one.
        windows_x64: Option<WindowsExe>,
    },
    Failed(String),
}

/// A Windows release asset that the in-app updater can safely expect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowsExe {
    pub url: String,
    pub size: u64,
    /// Lower-case hex SHA-256 published by GitHub for the release asset, when
    /// available. A download is never installed without one.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The release tag, including its leading `v`.
    pub version: String,
    pub url: String,
    pub windows_x64: Option<WindowsExe>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

/// Fetches the latest published release and compares it with this build.
pub fn check() -> Status {
    match fetch() {
        Ok(release) => {
            if is_newer(&release.version, current_version()) {
                Status::Available {
                    version: display_version(&release.version),
                    url: release.url,
                    windows_x64: release.windows_x64,
                }
            } else {
                Status::UpToDate
            }
        }
        Err(err) => Status::Failed(err),
    }
}

fn fetch() -> Result<Release, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(10))
        .build();
    let response = agent
        .get(API)
        .set("Accept", "application/vnd.github+json")
        .set(
            "User-Agent",
            concat!("Envelist/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .map_err(|err| err.to_string())?;
    let api: ApiRelease = response.into_json().map_err(|err| err.to_string())?;
    let windows_x64 = select_windows_exe(&api);
    Ok(Release {
        version: api.tag_name,
        url: if api.html_url.is_empty() {
            RELEASES_URL.to_owned()
        } else {
            api.html_url
        },
        windows_x64,
    })
}

/// Picks exactly one expected executable from this repository's download
/// path. Other assets, extra files, and redirects supplied by the API are not
/// candidates for installation.
fn select_windows_exe(api: &ApiRelease) -> Option<WindowsExe> {
    let expected = format!(
        "envelist-{}-windows-x64.exe",
        display_version(&api.tag_name)
    );
    let mut matches = api.assets.iter().filter(|asset| asset.name == expected);
    let asset = matches.next()?;
    if matches.next().is_some()
        || asset.size == 0
        || !asset
            .browser_download_url
            .starts_with(WINDOWS_DOWNLOAD_ROOT)
    {
        return None;
    }
    Some(WindowsExe {
        url: asset.browser_download_url.clone(),
        size: asset.size,
        sha256: asset.digest.as_deref().and_then(parse_sha256_digest),
    })
}

/// GitHub prefixes SHA-256 asset digests with `sha256:`. Only that algorithm
/// and a complete, lower-case-normalized hex digest are usable here.
pub fn parse_sha256_digest(value: &str) -> Option<String> {
    let (algorithm, digest) = value.split_once(':')?;
    if !algorithm.eq_ignore_ascii_case("sha256")
        || digest.len() != 64
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(digest.to_ascii_lowercase())
}

/// `v1.2.3`, `1.2` and pre-release suffixes all parse; anything else is `None`.
pub fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.trim().trim_start_matches(['v', 'V']);
    let core = value.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// True only when `latest` is a higher released version than `current`; an
/// unparseable tag never reports an update.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

pub fn display_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_tags_parse_with_prefix_and_suffix() {
        assert_eq!(parse_version("v0.5.0"), Some((0, 5, 0)));
        assert_eq!(parse_version("0.5"), Some((0, 5, 0)));
        assert_eq!(parse_version("1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2.3+build"), Some((1, 2, 3)));
        assert_eq!(parse_version("nightly"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn only_a_higher_release_counts_as_an_update() {
        assert!(is_newer("v0.5.1", "0.5.0"));
        assert!(is_newer("0.6.0", "0.5.9"));
        assert!(!is_newer("v0.5.0", "0.5.0"));
        assert!(!is_newer("0.4.9", "0.5.0"));
        assert!(!is_newer("nonsense", "0.5.0"));
    }

    #[test]
    fn release_json_yields_a_version_and_page() {
        let api: ApiRelease = serde_json::from_str(
            r#"{"tag_name":"v0.6.0","html_url":"https://github.com/CrazyOldWizard/envelist/releases/tag/v0.6.0"}"#,
        )
        .unwrap();
        assert_eq!(display_version(&api.tag_name), "0.6.0");
        assert!(api.html_url.ends_with("/v0.6.0"));
        assert!(select_windows_exe(&api).is_none());
    }

    #[test]
    fn windows_executable_is_selected_by_name_version_and_source() {
        let digest = "22f19900e5f4d7092cdf2eb1b1fe2099ce93e7d7f7e1832f228316c20b5a3796";
        let api: ApiRelease = serde_json::from_str(&format!(
            r#"{{
                "tag_name":"v0.8.0",
                "html_url":"https://github.com/CrazyOldWizard/Envelist/releases/tag/v0.8.0",
                "assets":[
                    {{"name":"envelist-0.8.0-windows-x64.zip","size":10,"browser_download_url":"https://github.com/CrazyOldWizard/Envelist/releases/download/v0.8.0/envelist-0.8.0-windows-x64.zip"}},
                    {{"name":"envelist-0.8.0-windows-x64.exe","size":123456,"digest":"sha256:{digest}","browser_download_url":"https://github.com/CrazyOldWizard/Envelist/releases/download/v0.8.0/envelist-0.8.0-windows-x64.exe"}}
                ]
            }}"#
        ))
        .unwrap();
        let exe = select_windows_exe(&api).unwrap();
        assert_eq!(exe.size, 123456);
        assert_eq!(exe.sha256.as_deref(), Some(digest));
        assert!(exe.url.ends_with("/v0.8.0/envelist-0.8.0-windows-x64.exe"));
    }

    #[test]
    fn a_wrong_version_or_duplicate_windows_asset_is_not_used() {
        let asset = |name: &str| ApiAsset {
            name: name.to_owned(),
            size: 10,
            digest: None,
            browser_download_url: format!(
                "https://github.com/CrazyOldWizard/Envelist/releases/download/v0.8.0/{name}"
            ),
        };
        let release = |assets| ApiRelease {
            tag_name: "v0.8.0".to_owned(),
            html_url: String::new(),
            assets,
        };

        assert!(
            select_windows_exe(&release(vec![asset("envelist-0.7.0-windows-x64.exe")])).is_none()
        );
        assert!(
            select_windows_exe(&release(vec![
                asset("envelist-0.8.0-windows-x64.exe"),
                asset("envelist-0.8.0-windows-x64.exe"),
            ]))
            .is_none()
        );
    }

    #[test]
    fn windows_asset_must_come_from_this_repository() {
        let api: ApiRelease = serde_json::from_str(
            r#"{
                "tag_name":"v0.8.0",
                "html_url":"",
                "assets":[{
                    "name":"envelist-0.8.0-windows-x64.exe",
                    "size":10,
                    "digest":"sha256:0000000000000000000000000000000000000000000000000000000000000000",
                    "browser_download_url":"https://example.invalid/envelist-0.8.0-windows-x64.exe"
                }]
            }"#,
        )
        .unwrap();
        assert!(select_windows_exe(&api).is_none());
    }

    #[test]
    fn only_a_complete_sha256_digest_is_accepted() {
        let digest = "ABCDEF0123456789abcdef0123456789ABCDEF0123456789abcdef0123456789";
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{digest}")),
            Some(digest.to_ascii_lowercase())
        );
        assert_eq!(parse_sha256_digest(&format!("sha512:{digest}")), None);
        assert_eq!(parse_sha256_digest("sha256:abc"), None);
        assert_eq!(
            parse_sha256_digest(
                "sha256:000000000000000000000000000000000000000000000000000000000000000g"
            ),
            None
        );
    }

    #[test]
    #[ignore = "hits the GitHub releases API"]
    fn live_release_lookup_succeeds() {
        match check() {
            Status::UpToDate | Status::Available { .. } => {}
            Status::Failed(err) => panic!("GitHub lookup failed: {err}"),
            Status::Idle | Status::Checking => unreachable!(),
        }
    }
}
