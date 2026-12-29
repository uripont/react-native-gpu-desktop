//! Links on Windows and Linux: the system opens one by starting the app
//! again with it, and that second copy hands it to the one already running.
//!
//! The running copy listens on a port of this machine alone and writes the
//! port, with a random token, to `instance` in the app's data folder. Whoever
//! can read that file is the same user, so the token is what lets a link in.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ring::rand::{SecureRandom, SystemRandom};

/// Long enough for a busy machine, short enough to start the app instead.
const PATIENCE: Duration = Duration::from_secs(2);
/// A token, a link and their line ends.
const LONGEST_MESSAGE: u64 = 64 * 1024;
const TAKEN: &[u8] = b"taken\n";

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("instance")
}

/// Gives the link to the running copy of the app. False when there is none.
pub(super) fn hand_over(data_dir: &Path, link: &str) -> bool {
    let sent = || -> io::Result<bool> {
        let instance = std::fs::read_to_string(file(data_dir))?;
        let Some((port, token)) = instance.trim().split_once(' ') else {
            return Ok(false);
        };
        let port: u16 = port.parse().map_err(io::Error::other)?;
        let mut stream = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), PATIENCE)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.write_all(format!("{token}\n{link}\n").as_bytes())?;
        let mut answer = Vec::new();
        stream.take(TAKEN.len() as u64).read_to_end(&mut answer)?;
        Ok(answer == TAKEN)
    };
    // No file, or one left by a copy that has ended: nobody to give it to.
    sent().unwrap_or(false)
}

/// Listens for the links other copies of the app are started with.
pub(super) fn listen(data_dir: &Path, deliver: impl Fn(String) + Send + 'static) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let mut random = [0u8; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| io::Error::other("no random numbers"))?;
    let token: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    std::fs::create_dir_all(data_dir)?;
    let instance = format!("{} {token}\n", listener.local_addr()?.port());
    write_private(&file(data_dir), &instance)?;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Ok(Some(link)) = receive(&stream, &token) {
                deliver(link);
            }
        }
    });
    Ok(())
}

fn receive(mut stream: &TcpStream, token: &str) -> io::Result<Option<String>> {
    stream.set_read_timeout(Some(PATIENCE))?;
    let mut lines = BufReader::new(stream.take(LONGEST_MESSAGE)).lines();
    let mut line = || lines.next().transpose().map(Option::unwrap_or_default);
    if line()? != token {
        return Ok(None);
    }
    let link = line()?;
    stream.write_all(TAKEN)?;
    Ok(Some(link).filter(|link| !link.is_empty()))
}

/// A file only its owner can read. On Windows the data folder is already
/// the user's own.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    // An older file would keep the permissions it has.
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_second_copy_hands_its_link_to_the_first() {
        let dir = std::env::temp_dir().join(format!("rngpu-instance-{}", std::process::id()));
        assert!(!hand_over(&dir, "app://early"));
        let (sender, links) = mpsc::channel();
        listen(&dir, move |link| sender.send(link).unwrap()).unwrap();
        assert!(hand_over(&dir, "app://día?a=1&b=2"));
        assert_eq!(
            links.recv_timeout(PATIENCE).as_deref(),
            Ok("app://día?a=1&b=2")
        );

        let instance = std::fs::read_to_string(file(&dir)).unwrap();
        let port = instance.split_once(' ').unwrap().0;
        std::fs::write(file(&dir), format!("{port} guessed\n")).unwrap();
        assert!(!hand_over(&dir, "app://stranger"));
        assert!(links.try_recv().is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
