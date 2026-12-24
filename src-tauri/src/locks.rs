//! Sloten die voor elke launcher op deze computer gelden: het venster, de opdrachtregel en
//! de verbinding met AI zijn aparte programma's. Een slot verdwijnt vanzelf als het
//! programma stopt, ook als dat vastliep.

use crate::folders;
use std::fs::{File, TryLockError};
use std::io::{Read, Seek, Write};

/// Zolang dit bestaat, is het bezet. Is er geen plek voor een slot, dan gaat het werk
/// gewoon door.
#[derive(Debug)]
pub struct Lock(Option<File>);

fn file(name: &str) -> Option<File> {
    let folder = folders::state()?.join("locks");
    std::fs::create_dir_all(&folder).ok()?;
    File::options().read(true).write(true).create(true).truncate(false).open(folder.join(name)).ok()
}

/// Wacht tot het vrij is. Alleen voor wat even duurt.
pub fn wait(name: &str) -> Lock {
    Lock(file(name).filter(|file| file.lock().is_ok()))
}

/// `None`: een ander heeft het.
pub fn take(name: &str) -> Option<Lock> {
    match file(name) {
        Some(file) if matches!(file.try_lock(), Err(TryLockError::WouldBlock)) => None,
        file => Some(Lock(file)),
    }
}

impl Lock {
    /// Een getal dat blijft staan als het slot weg is.
    pub fn write(&mut self, number: u64) {
        if let Some(file) = &mut self.0 {
            let _ = file.set_len(0).and_then(|()| file.rewind()).and_then(|()| write!(file, "{number}"));
        }
    }

    pub fn read(&mut self) -> Option<u64> {
        let mut text = String::new();
        self.0.as_mut()?.read_to_string(&mut text).ok()?;
        text.parse().ok()
    }
}
