// New versions of this app. They are on GitHub beside the installers: a small
// file says what the newest one is, and each download is signed with the key
// below, so only what we published can take this app's place.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use base64::Engine as _;
use futures_util::StreamExt;
use serde_json::Value;

const LIST: &str = "https://github.com/colesites/kontinueai/releases/latest/download/latest.json";
/// The public half of the key releases are signed with.
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEFCM0I0OEU3Q0RCRDEzNkYKUldSdkU3M041MGc3cTFFYVBZWlp6NlNlVUE3bDdZQ3EzLzZ4U05GazJBaUtzSUxDbmdGY21Ga3UK";
/// Far more than the app is; anything larger isn't it.
const MOST: u64 = 600_000_000;
const PATIENCE: Duration = Duration::from_secs(20);

pub fn version() -> &'static str { env!("CARGO_PKG_VERSION") }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Release { pub version: String, pub notes: String, /** When it came out; 0 when it doesn't say. */ pub at: f64, url: String, signature: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    #[default]
    Unknown,
    Checking,
    /// This is the newest.
    Current,
    /// Nothing was published yet.
    Nothing,
    Found(Release),
    Getting(Release, f32),
    /// In place; it starts the next time the app does.
    Ready(String),
    Failed(String),
}

/// "darwin-aarch64"
fn platform() -> String {
    let system = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    format!("{system}-{}", std::env::consts::ARCH)
}

/// The release in the list, when it is newer than `now` and there is one for this computer.
fn newer(list: &Value, now: &str, platform: &str) -> Result<Option<Release>> {
    let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_string();
    let version = text(&list["version"]).trim_start_matches('v').to_string();
    let next = semver::Version::parse(&version).context("The list of versions couldn't be read.")?;
    if next <= semver::Version::parse(now)? { return Ok(None) }
    let one = &list["platforms"][platform];
    let (url, signature) = (text(&one["url"]), text(&one["signature"]));
    if url.is_empty() || signature.is_empty() { return Ok(None) }
    ensure!(url.starts_with("https://github.com/colesites/"), "The download is somewhere it shouldn't be.");
    let at = chrono::DateTime::parse_from_rfc3339(&text(&list["pub_date"])).map_or(0.0, |at| at.timestamp_millis() as f64);
    Ok(Some(Release { version, notes: text(&list["notes"]), at, url, signature }))
}

fn client() -> Result<reqwest::Client> { Ok(reqwest::Client::builder().user_agent("Kontinue AI").connect_timeout(PATIENCE).build()?) }

/// Asks what the newest version is.
pub async fn look() -> State {
    let ask = async {
        let answer = client()?.get(LIST).timeout(PATIENCE).send().await.context("The list of versions couldn't be reached.")?;
        if answer.status() == reqwest::StatusCode::NOT_FOUND { return Ok(State::Nothing) }
        let list: Value = answer.error_for_status().context("The list of versions couldn't be read.")?.json().await.context("The list of versions couldn't be read.")?;
        Ok::<_, anyhow::Error>(newer(&list, version(), &platform())?.map_or(State::Current, State::Found))
    };
    ask.await.unwrap_or_else(|error| State::Failed(error.to_string()))
}

/// Whether it is ours: signed with our key, and whole.
fn ours(bytes: &[u8], signature: &str, key: &str) -> Result<()> {
    let open = |text: &str| -> Result<String> { Ok(String::from_utf8(base64::engine::general_purpose::STANDARD.decode(text)?)?) };
    let key = minisign_verify::PublicKey::decode(&open(key)?)?;
    let signature = minisign_verify::Signature::decode(&open(signature)?)?;
    key.verify(bytes, &signature, true).context("The download isn't signed by Kontinue, so it wasn't used.")
}

/// Downloads it, checks it and puts it in place of this app.
pub async fn get(release: Release, mut progress: impl FnMut(f32)) -> Result<()> {
    let place = place()?;
    let answer = client()?.get(&release.url).send().await?.error_for_status().context("The download isn't there.")?;
    let size = answer.content_length().unwrap_or_default();
    ensure!(size <= MOST, "The download is far larger than the app.");
    let (mut bytes, mut stream) = (Vec::with_capacity(size as usize), answer.bytes_stream());
    while let Some(piece) = tokio::time::timeout(PATIENCE * 3, stream.next()).await.context("The download stopped.")? {
        bytes.extend_from_slice(&piece.context("The download stopped.")?);
        ensure!(bytes.len() as u64 <= MOST, "The download is far larger than the app.");
        if size > 0 { progress((bytes.len() as f32 / size as f32).min(1.0)); }
    }
    tokio::task::spawn_blocking(move || {
        ours(&bytes, &release.signature, KEY)?;
        install(&bytes, &place)
    }).await?
}

/// The app that is running, if it is one that can be replaced.
fn place() -> Result<PathBuf> {
    let running = std::env::current_exe()?;
    if cfg!(target_os = "macos") {
        let app = running.ancestors().find(|one| one.extension().is_some_and(|end| end == "app"));
        return app.map(Path::to_path_buf).context("This copy was started from its code. Updates are for the installed app.");
    }
    if cfg!(target_os = "linux") {
        return std::env::var_os("APPIMAGE").map(PathBuf::from).context("Get the new version the way you got this one.");
    }
    // The installer leaves its other half beside the app.
    ensure!(running.with_file_name("uninstall.exe").is_file(), "This copy wasn't installed. Get the new version from the website.");
    Ok(running)
}

/// The installer that was downloaded. On Windows an app can't be replaced while
/// it runs, so it does that between this app and the next.
static SETUP: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Whether this copy can update itself at all.
pub fn can() -> bool { place().is_ok() }

/// Swaps the app for what is in the archive. The old one steps aside first and
/// comes back when anything goes wrong.
fn install(bytes: &[u8], app: &Path) -> Result<()> {
    if cfg!(windows) {
        // A new folder with a name nobody can guess: what is in it is run.
        let folder = std::env::temp_dir().join(format!("kontinue-update-{:016x}", rand::random::<u64>()));
        std::fs::create_dir(&folder)?;
        let setup = folder.join("Kontinue AI setup.exe");
        std::fs::write(&setup, bytes)?;
        let _ = SETUP.set(setup);
        return Ok(());
    }
    let folder = app.parent().context("The app isn't in a folder.")?;
    let work = folder.join(format!(".kontinue-update-{:08x}", rand::random::<u32>()));
    std::fs::create_dir(&work).with_context(|| format!("Kontinue can't change what is in {}. Get the new version from the website.", folder.display()))?;
    let done = swap(bytes, app, &work);
    let _ = std::fs::remove_dir_all(&work);
    done
}

fn swap(bytes: &[u8], app: &Path, work: &Path) -> Result<()> {
    let old = work.join("old");
    let new = if app.extension().is_some_and(|end| end == "app") {
        let inside = work.join("new");
        std::fs::create_dir(&inside)?;
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        archive.set_preserve_permissions(true);
        archive.unpack(&inside).context("The download couldn't be opened.")?;
        let new = std::fs::read_dir(&inside)?.flatten().map(|one| one.path()).find(|one| one.extension().is_some_and(|end| end == "app")).context("There is no app in the download.")?;
        ensure!(new.join("Contents/Info.plist").is_file() && new.join("Contents/MacOS").is_dir(), "The app in the download isn't whole.");
        new
    } else {
        let new = work.join("new");
        std::fs::write(&new, bytes)?;
        std::fs::set_permissions(&new, std::fs::metadata(app)?.permissions())?;
        new
    };
    std::fs::rename(app, &old).context("The app couldn't be moved aside.")?;
    if let Err(error) = std::fs::rename(&new, app) {
        std::fs::rename(&old, app).context("The app couldn't be put back. Get it from the website.")?;
        return Err(error).context("The new version couldn't be put in place.");
    }
    Ok(())
}

/// Opens the app again once this one is gone.
pub fn again() -> Result<()> {
    // Passive, and opens the app when it is done.
    if let Some(setup) = SETUP.get() { std::process::Command::new(setup).args(["/P", "/R"]).spawn()?; return Ok(()) }
    let id = std::process::id();
    let (app, open) = match place() { Ok(app) if cfg!(target_os = "macos") => (app, "/usr/bin/open \"$0\""), Ok(app) => (app, "exec \"$0\""), Err(_) => (std::env::current_exe()?, "exec \"$0\"") };
    if cfg!(windows) { std::process::Command::new(app).spawn()?; return Ok(()) }
    engine::system::command("/bin/sh").arg("-c").arg(format!("n=0; while kill -0 {id} 2>/dev/null && [ $n -lt 150 ]; do sleep 0.2; n=$((n+1)); done; {open}")).arg(app).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(version: &str, url: &str) -> Value {
        json!({ "version": version, "notes": "Faster", "pub_date": "2026-12-28T10:00:00Z", "platforms": { "darwin-x86_64": { "url": url, "signature": "c2ln" } } })
    }

    #[test]
    fn only_newer_versions_for_this_computer_count() {
        let good = "https://github.com/colesites/kontinueai/releases/download/v/app.tar.gz";
        let found = |version: &str, platform: &str| newer(&list(version, good), "0.3.0-alpha.1", platform).unwrap().map(|one| one.version);
        assert_eq!(found("v0.3.0-alpha.2", "darwin-x86_64").as_deref(), Some("0.3.0-alpha.2"));
        assert_eq!(found("0.3.0", "darwin-x86_64").as_deref(), Some("0.3.0"), "the finished version is newer than its tries");
        assert_eq!(found("0.3.0-alpha.1", "darwin-x86_64"), None);
        assert_eq!(found("0.2.9", "darwin-x86_64"), None);
        assert_eq!(found("0.4.0", "linux-x86_64"), None);
        assert!(newer(&list("0.4.0", "https://example.com/app.tar.gz"), "0.3.0", "darwin-x86_64").is_err());
        assert!(newer(&json!({ "version": "soon" }), "0.3.0", "darwin-x86_64").is_err());
    }

    #[test]
    fn only_what_is_signed_is_used() {
        // The example of the tool that signs.
        let pack = |text: &str| base64::engine::general_purpose::STANDARD.encode(text);
        let key = pack("untrusted comment: minisign public key E7620F1842B4E81F\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3");
        let signed = pack("untrusted comment: signature from minisign secret key\nRWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=\ntrusted comment: timestamp:1555779966\tfile:test\nQtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==");
        assert!(ours(b"test", &signed, &key).is_ok());
        assert!(ours(b"tent", &signed, &key).is_err());
        assert!(ours(b"test", &signed, KEY).is_err(), "someone else's key");
        assert!(ours(b"test", "nothing", KEY).is_err());
        // As package/build.sh signs, with a key made for this test.
        let (key, signed) = (
            "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEMwOUI2NTlDNzAzQTU2RTMKUldUalZqcHduR1did0loU2oxeFNjTGQzMEtxVmloQ014UHcvL25NRmJRSXRPVy9PZzNmK0RzTG8K",
            "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIGNhcmdvLXBhY2thZ2VyIHNlY3JldCBrZXkKUlVUalZqcHduR1did0p2emJmNXBVdi93OHZET09DTUtMejFkSjFhMktVVkdsMEtSdGZFVlZoWWxUbDBvTEhIdWlJaUE1ZGszaDNFM01KZ1p2SDdpcjZUTG5Pei9nKzVKb0FZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NTgxNTg5CWZpbGU6c21hbGwudHh0Clh1WU9vaVFrSUVzRWhUQ0t5cGh1RGJrL1JVOUdHWHJKeGY0VWljTWQvUEV3eG03OTVMQ3UwUm5DSVV5Vng2dDRFZk5VUTRnekczMS9ibXRSWVZ1TER3PT0K",
        );
        assert!(ours(b"Kontinue", signed, key).is_ok());
    }

    fn archive(name: &str) -> Vec<u8> {
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
        for (path, words) in [("Contents/Info.plist", "new"), ("Contents/MacOS/kontinue-desktop", "new")] {
            let mut head = tar::Header::new_gnu();
            head.set_size(words.len() as u64);
            head.set_mode(0o755);
            tar.append_data(&mut head, format!("{name}/{path}"), words.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    #[cfg_attr(windows, ignore = "the installer does this there")]
    fn the_app_is_swapped_or_left_alone() {
        let folder = std::env::temp_dir().join(format!("kontinue-update-test-{}", std::process::id()));
        let app = folder.join("Kontinue.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), "old").unwrap();
        let now = || std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
        assert!(install(b"not an archive", &app).is_err());
        assert!(install(&archive("Kontinue"), &app).is_err(), "no app inside");
        assert_eq!(now(), "old");
        install(&archive("Kontinue AI.app"), &app).unwrap();
        assert_eq!(now(), "new");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left behind");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
