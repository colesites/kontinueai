//! One Kontinue at a time. Two would write over each other's saved work, so
//! opening it again only brings the window you have to the front.

use std::{fs::{File, TryLockError}, io::{self, Read, Write}, net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream}, path::Path, time::Duration};

use crate::links;

pub enum Start {
    /// Keep it for as long as the app runs.
    First(Only),
    /// Another one is open, and was told to come forward.
    Again,
}

pub struct Only { _lock: File, calls: TcpListener }

/// Who has the folder. An error means this system can't tell, which must not keep you out.
/// `link` is what it was opened with, for the first one to follow.
pub fn start(folder: &Path, link: Option<&str>) -> io::Result<Start> {
    std::fs::create_dir_all(folder)?;
    let lock = File::options().create(true).truncate(false).write(true).open(folder.join("open.lock"))?;
    // Beside the lock and not in it: Windows lets nobody else read a locked file.
    let door = folder.join("open.port");
    match lock.try_lock() {
        Ok(()) => {
            let calls = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            std::fs::write(door, calls.local_addr()?.port().to_string())?;
            Ok(Start::First(Only { _lock: lock, calls }))
        }
        Err(TryLockError::WouldBlock) => {
            // It may be on its way out, or not listening yet; there is still only one.
            if let Some(port) = std::fs::read_to_string(door).ok().and_then(|port| port.trim().parse().ok()) {
                if let Ok(mut call) = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_secs(1)) {
                    let _ = call.write_all(link.unwrap_or_default().as_bytes());
                }
            }
            Ok(Start::Again)
        }
        Err(TryLockError::Error(error)) => Err(error),
    }
}

impl Only {
    /// Calls you each time somebody opens the app again. Of what they say only a
    /// link of ours counts: any program on this computer can call.
    pub fn called(self, then: impl Fn(Option<String>) + Send + 'static) {
        let Self { _lock: lock, calls } = self;
        std::thread::spawn(move || {
            // Named here, or the thread takes only `calls` and the lock is let go at once.
            let _lock = lock;
            for call in calls.incoming().flatten() {
                let mut said = Vec::new();
                let _ = call.set_read_timeout(Some(Duration::from_secs(1)));
                let _ = call.take(links::MOST as u64 + 1).read_to_end(&mut said);
                then(String::from_utf8(said).ok().filter(|said| links::ours(said)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_it_again_calls_the_first() {
        let folder = std::env::temp_dir().join(format!("kontinue-single-{}", rand::random::<u64>()));
        let Start::First(only) = start(&folder, None).unwrap() else { panic!("nobody else has this folder") };
        let (tell, told) = std::sync::mpsc::channel();
        only.called(move |link| drop(tell.send(link)));
        for (link, heard) in [(None, None), (Some("kontinueai://auth/callback?ticket=t"), Some("kontinueai://auth/callback?ticket=t")), (Some("https://example.com"), None)] {
            assert!(matches!(start(&folder, link).unwrap(), Start::Again));
            assert_eq!(told.recv_timeout(Duration::from_secs(5)).expect("the first one hears of it").as_deref(), heard);
        }
        // Another folder is another app, as with a development build.
        assert!(matches!(start(&folder.join("other"), None).unwrap(), Start::First(_)));
    }
}
