// kontinue-sign <file>...  signs files that update an installed copy; each gets
//                          a .sig beside it.
// kontinue-sign --check    only sees whether the key is the right one.
//
// The key is in KONTINUE_SIGNING_KEY, its password in KONTINUE_SIGNING_KEY_PASSWORD.
// Copies of the app take an update only when it is signed with the key they
// know, so every signature is checked with that one before it counts.

use std::{env, fs, path::Path, process::ExitCode, time::SystemTime};

use base64::{Engine as _, engine::general_purpose::STANDARD};

/// The public half, which is in every copy of the app.
const TRUSTED: &str = include_str!("../update-key.pub");

type Result<T> = std::result::Result<T, String>;

/// Keys and signatures are text in base64. A saved one may have a line end after it.
fn text(coded: &str) -> Option<String> { String::from_utf8(STANDARD.decode(coded.trim()).ok()?).ok() }

fn open(key: &str, password: &str) -> Result<minisign::SecretKey> {
    let locked = text(key).filter(|key| key.lines().count() > 1).and_then(|key| minisign::SecretKeyBox::from_string(&key).ok()).ok_or("KONTINUE_SIGNING_KEY isn't a signing key.")?;
    locked.into_secret_key(Some(password.into())).map_err(|_| "The password doesn't open the signing key.".into())
}

fn sign(bytes: &[u8], name: &str, key: &minisign::SecretKey, trusted: &str) -> Result<String> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let about = format!("timestamp:{now}\tfile:{name}");
    let signature = minisign::sign(None, key, bytes, Some(&about), Some("signature from the Kontinue AI release key")).map_err(|error| error.to_string())?;
    let signature = STANDARD.encode(signature.to_string());
    check(bytes, &signature, trusted)?;
    Ok(signature)
}

/// The way src/update.rs does it.
fn check(bytes: &[u8], signature: &str, trusted: &str) -> Result<()> {
    let key = text(trusted).and_then(|key| minisign_verify::PublicKey::decode(&key).ok()).ok_or("package/update-key.pub isn't a key.")?;
    let signature = text(signature).and_then(|one| minisign_verify::Signature::decode(&one).ok()).ok_or("The signature can't be read.")?;
    key.verify(bytes, &signature, true).map_err(|_| "This is another key than the one installed copies trust, so none of them would update.".into())
}

fn run() -> Result<()> {
    let key = open(&env::var("KONTINUE_SIGNING_KEY").unwrap_or_default(), &env::var("KONTINUE_SIGNING_KEY_PASSWORD").unwrap_or_default())?;
    let files: Vec<String> = env::args().skip(1).collect();
    if files == ["--check"] {
        sign(b"Kontinue", "check", &key, TRUSTED)?;
        println!("The signing key is the one installed copies trust.");
        return Ok(());
    }
    for file in files {
        let bytes = fs::read(&file).map_err(|error| format!("{file}: {error}"))?;
        let name = Path::new(&file).file_name().unwrap_or_default().to_string_lossy();
        fs::write(format!("{file}.sig"), sign(&bytes, &name, &key, TRUSTED)?).map_err(|error| format!("{file}.sig: {error}"))?;
        println!("signed {name}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let Err(error) = run() else { return ExitCode::SUCCESS };
    // GitHub shows a line that starts like this on the run's page.
    eprintln!("{}{error}", if env::var_os("GITHUB_ACTIONS").is_some() { "::error::" } else { "" });
    ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pair the way Tauri makes it.
    fn pair(password: &str) -> (String, String) {
        let pair = minisign::KeyPair::generate_encrypted_keypair(Some(password.into())).unwrap();
        (STANDARD.encode(pair.sk.to_box(None).unwrap().to_string()), STANDARD.encode(pair.pk.to_box().unwrap().to_string()))
    }

    #[test]
    fn a_key_with_an_empty_password_signs_what_the_app_takes() {
        let (key, trusted) = pair("");
        let opened = open(&format!("{key}\n"), "").unwrap();
        let signature = sign(b"the app", "app.tar.gz", &opened, &trusted).unwrap();
        assert!(check(b"the app", &signature, &trusted).is_ok());
        assert!(check(b"another app", &signature, &trusted).is_err());
    }

    #[test]
    fn a_key_nobody_trusts_or_that_stays_shut_is_said() {
        let (key, _) = pair("secret");
        assert!(sign(b"the app", "app.tar.gz", &open(&key, "secret").unwrap(), TRUSTED).unwrap_err().contains("installed copies trust"));
        assert_eq!(open(&key, "").err().unwrap(), "The password doesn't open the signing key.");
        assert_eq!(open("", "").err().unwrap(), "KONTINUE_SIGNING_KEY isn't a signing key.");
    }
}
