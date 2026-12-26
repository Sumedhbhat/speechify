use crate::Result;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::io::Write;
use std::path::Path;

pub fn read_if_present(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(saved) => Ok(Some(saved)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub fn load_or_default<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    let Some(saved) = read_if_present(path)? else {
        return Ok(T::default());
    };
    match serde_json::from_slice(&saved) {
        Ok(value) => Ok(value),
        Err(error) => {
            let damaged = path.with_extension("damaged.json");
            let kept = fs::rename(path, &damaged);
            let note = if kept.is_ok() { "kept a copy" } else { "could not keep a copy" };
            eprintln!(
                "speechify: {} could not be read ({error}); {note}; using the defaults",
                path.display()
            );
            Ok(T::default())
        }
    }
}

pub fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let partial = path.with_extension("partial");
    let mut file = fs::File::create(&partial)?;
    file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
    file.sync_all()?;
    fs::rename(partial, path)?;
    Ok(())
}
