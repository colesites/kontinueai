// The sign-in, kept in the system's keychain and never in a file.

use anyhow::{Context, Result};
use keyring::Entry;

const SERVICE: &str = "ai.kontinue.native";

#[derive(Clone)]
pub struct Vault {
    /// One per Clerk instance, so a development build never uses your real sign-in.
    account: String,
}

impl Vault {
    pub fn new(account: &str) -> Self {
        Self { account: account.to_string() }
    }

    fn entry(&self) -> Result<Entry> {
        Entry::new(SERVICE, &self.account).context("The keychain isn't available.")
    }

    pub fn read(&self) -> Result<Option<String>> {
        match self.entry()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(error).context("Your sign-in couldn't be read from the keychain."),
        }
    }

    pub fn write(&self, secret: &str) -> Result<()> {
        self.entry()?.set_password(secret).context("Your sign-in couldn't be saved to the keychain.")
    }

    pub fn clear(&self) {
        if let Ok(entry) = self.entry() {
            let _ = entry.delete_credential();
        }
    }
}
