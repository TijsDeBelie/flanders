use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
};

use serde_json::Value;

pub struct Journal {
    file: File,
    sequence: u32,
    bytes: u64,
}

impl Journal {
    pub fn create(path: &Path) -> Result<Self, String> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self {
            file,
            sequence: 0,
            bytes: 0,
        })
    }

    pub fn record(&mut self, tick: u64, mut command: Value) -> io::Result<()> {
        if self.sequence > i32::MAX as u32 || tick > i32::MAX as u64 {
            return Err(io::Error::other("native order exceeds the replay range"));
        }
        command["tick"] = tick.into();
        command["n"] = self.sequence.into();
        let mut line = serde_json::to_vec(&command)?;
        line.push(b'\n');
        if let Err(error) = self.file.write_all(&line) {
            let _ = self.file.set_len(self.bytes);
            return Err(error);
        }
        self.bytes += line.len() as u64;
        self.sequence += 1;
        Ok(())
    }

    pub fn sync(&self) -> io::Result<()> {
        self.file.sync_data()
    }
}
