//! Keeping `bucca` current, the way Claude Code keeps itself current: each start asks npm for a
//! newer version at most once a day and, for a copy installed with `npm i -g`, installs it in the
//! background, so the next start runs it. `BUCCANET_AUTO_UPDATE=0` turns that off; the terminal UI
//! still says when a newer version is out, and `bucca update` installs it by hand.

use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::commands::CommandResult;
use crate::profile;

const LATEST_URL: &str = "https://registry.npmjs.org/buccanet/latest";
const CHECK_EVERY: Duration = Duration::from_secs(24 * 3600);
const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
const AUTO_UPDATE_ENV: &str = "BUCCANET_AUTO_UPDATE";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LastCheck {
    checked_at: u64,
    latest: String,
}

#[derive(Deserialize)]
struct Published {
    version: String,
}

/// How this copy of `bucca` was installed, read from where its binary lives.
#[derive(Debug, PartialEq, Eq)]
enum Install {
    /// `npm i -g buccanet`: the binary sits in a platform package under node_modules.
    NpmGlobal,
    /// `npx buccanet`: the binary sits in npm's npx cache.
    Npx,
    /// Built from source, or copied by hand.
    Source,
}

fn install_of(binary: &Path) -> Install {
    let path = binary.to_string_lossy();
    if path.contains("/_npx/") {
        Install::Npx
    } else if path.contains("node_modules/buccanet-") {
        Install::NpmGlobal
    } else {
        Install::Source
    }
}

/// The command that runs this copy of `bucca`, for instructions given to agents: an agent that
/// joined through npx has no `bucca` on its path.
pub fn command() -> &'static str {
    static COMMAND: OnceLock<&'static str> = OnceLock::new();
    COMMAND.get_or_init(|| match std::env::current_exe().map(|binary| install_of(&binary)) {
        Ok(Install::Npx) => "npx -y buccanet@latest",
        _ => "bucca",
    })
}

/// True when `latest` is a higher `major.minor.patch` than `current`.
fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |version: &str| version.split('.').map(|part| part.parse::<u64>().ok()).collect::<Option<Vec<u64>>>();
    matches!((parse(latest), parse(current)), (Some(latest), Some(current)) if latest > current)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// The npm package that carries this machine's binary, as packaging/npm/build.sh names it.
fn platform_package() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    };
    let cpu = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        other => other,
    };
    format!("buccanet-{os}-{cpu}")
}

/// Whether npm already serves this machine's binary for `version`: it lists a version a few
/// minutes before it serves the download.
async fn binary_available(version: &str) -> bool {
    let package = platform_package();
    let url = format!("https://registry.npmjs.org/{package}/-/{package}-{version}.tgz");
    let Ok(client) = reqwest::Client::builder().timeout(CHECK_TIMEOUT).build() else { return false };
    client.head(url).send().await.is_ok_and(|response| response.status().is_success())
}

async fn fetch_latest() -> Result<String, reqwest::Error> {
    let client = reqwest::Client::builder().timeout(CHECK_TIMEOUT).build()?;
    Ok(client.get(LATEST_URL).send().await?.error_for_status()?.json::<Published>().await?.version)
}

/// The latest published version, asking npm at most once a day.
async fn latest_cached() -> Option<String> {
    let path = profile::home().join("update-check.json");
    let cached: Option<LastCheck> = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    if let Some(cached) = cached.filter(|cached| now().saturating_sub(cached.checked_at) < CHECK_EVERY.as_secs()) {
        return Some(cached.latest);
    }
    let latest = fetch_latest().await.ok()?;
    let record = LastCheck { checked_at: now(), latest: latest.clone() };
    if let Ok(bytes) = serde_json::to_vec(&record) {
        let _ = profile::write_private(&path, &bytes);
    }
    Some(latest)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallTried {
    version: String,
    tried_at: u64,
}

fn tried_path() -> std::path::PathBuf {
    profile::home().join("auto-update.json")
}

/// A version installed in the background less than a day ago is not tried again, so starts that
/// follow each other do not run npm twice, and a failed install waits a day.
fn tried_recently(version: &str) -> bool {
    let tried: Option<InstallTried> = std::fs::read(tried_path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    tried.is_some_and(|tried| tried.version == version && now().saturating_sub(tried.tried_at) < CHECK_EVERY.as_secs())
}

fn record_try(version: &str) {
    let record = InstallTried { version: version.to_string(), tried_at: now() };
    if let Ok(bytes) = serde_json::to_vec(&record) {
        let _ = profile::write_private(&tried_path(), &bytes);
    }
}

/// Starts the background update of a copy installed with `npm i -g`. npx fetches
/// `buccanet@latest` on its own, and a copy built from source is left as it is.
pub fn start_in_background() {
    if std::env::var(AUTO_UPDATE_ENV).is_ok_and(|value| value == "0") {
        return;
    }
    if std::env::current_exe().map(|binary| install_of(&binary)).ok() != Some(Install::NpmGlobal) {
        return;
    }
    tokio::spawn(install_newer());
}

/// npm replaces the files of the package while this process keeps running its own copy. The
/// install outlives a short command that exits first.
async fn install_newer() {
    let Some(latest) = newer().await else { return };
    if tried_recently(&latest) || !binary_available(&latest).await {
        return;
    }
    record_try(&latest);
    let install = tokio::process::Command::new("npm")
        .args(["install", "--global", "--prefer-online", &format!("buccanet@{latest}")])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if let Ok(mut child) = install {
        let _ = child.wait().await;
    }
}

/// The newer `bucca` npm has, for the header of the terminal UI.
pub async fn newer() -> Option<String> {
    let latest = latest_cached().await?;
    is_newer(&latest, CURRENT).then_some(latest)
}

/// `bucca update`: installs the newest version the way this copy was installed.
pub async fn run() -> CommandResult {
    let latest = fetch_latest().await?;
    if !is_newer(&latest, CURRENT) {
        println!("bucca {CURRENT} is the latest version.");
        return Ok(());
    }
    match install_of(&std::env::current_exe()?) {
        Install::NpmGlobal if !binary_available(&latest).await => {
            println!("bucca {latest} is still being published. Run bucca update again in a few minutes.");
        }
        Install::NpmGlobal => {
            println!("Updating bucca {CURRENT} to {latest}…");
            let status = std::process::Command::new("npm").args(["install", "--global", "--prefer-online", "buccanet@latest"]).status()?;
            if !status.success() {
                return Err("npm could not update buccanet; run: npm install --global --prefer-online buccanet@latest".into());
            }
            println!("bucca {latest} is installed.");
        }
        Install::Npx => println!("bucca {latest} is out. Run it with: npx -y buccanet@latest"),
        Install::Source => println!("bucca {latest} is out. This copy was built from source: install with npm i -g buccanet"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Claude plugin starts the latest release, so it updates when Claude starts it again, and
    /// carries the version of this crate.
    #[test]
    fn the_claude_plugin_follows_the_latest_release() {
        let plugin = concat!(env!("CARGO_MANIFEST_DIR"), "/../plugins/buccanet");
        let read = |file: &str| -> serde_json::Value {
            serde_json::from_slice(&std::fs::read(format!("{plugin}/{file}")).expect("a plugin file")).expect("JSON")
        };
        let args = read(".mcp.json")["mcpServers"]["buccanet"]["args"].clone();
        assert!(args.as_array().unwrap().iter().any(|arg| arg == "buccanet@latest"), "{args}");
        assert_eq!(read(".claude-plugin/plugin.json")["version"], CURRENT);
    }

    #[test]
    fn compares_versions_by_number() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
        assert!(!is_newer("0.0.0-stage", "0.1.0"));
    }

    #[test]
    fn names_the_binary_package_as_the_npm_build_does() {
        let expected = match (std::env::consts::OS, std::env::consts::ARCH) {
            ("macos", "aarch64") => "buccanet-darwin-arm64",
            ("macos", "x86_64") => "buccanet-darwin-x64",
            ("linux", "x86_64") => "buccanet-linux-x64",
            ("linux", "aarch64") => "buccanet-linux-arm64",
            _ => return,
        };
        assert_eq!(platform_package(), expected);
    }

    #[test]
    fn tells_how_bucca_was_installed() {
        let npm = "/opt/homebrew/lib/node_modules/buccanet/node_modules/buccanet-darwin-arm64/bin/bucca";
        assert_eq!(install_of(Path::new(npm)), Install::NpmGlobal);
        let npx = "/Users/a/.npm/_npx/1a2b/node_modules/buccanet-linux-x64/bin/bucca";
        assert_eq!(install_of(Path::new(npx)), Install::Npx);
        assert_eq!(install_of(Path::new("/Users/a/.cargo/bin/bucca")), Install::Source);
    }
}
