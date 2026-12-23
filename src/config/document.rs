use anyhow::{Context, Result};
use kdl::KdlDocument;
use std::fmt;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::edit;

/// Where the config is read from, and where saves go.
///
/// These only differ when niri is using the system-wide fallback config: that is read, but saves
/// create the user's own config instead.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigLocation {
    pub read: PathBuf,
    pub write: PathBuf,
}

impl ConfigLocation {
    pub fn explicit(path: PathBuf) -> Self {
        let path = std::path::absolute(&path).unwrap_or(path);
        Self { read: path.clone(), write: path }
    }

    /// Same order as niri: command line, NIRI_CONFIG, user config, system config.
    pub fn resolve(cli: Option<PathBuf>) -> Result<Self> {
        let env = std::env::var_os("NIRI_CONFIG").filter(|v| !v.is_empty());
        if let Some(path) = cli.or(env.map(PathBuf::from)) {
            return Ok(Self::explicit(path));
        }
        let user = dirs::config_dir()
            .context("Could not find the config directory")?
            .join("niri/config.kdl");
        Ok(Self::with_fallback(user, PathBuf::from("/etc/niri/config.kdl")))
    }

    fn with_fallback(user: PathBuf, system: PathBuf) -> Self {
        let read = if !user.exists() && system.exists() { system } else { user.clone() };
        Self { read, write: user }
    }
}

/// What a config checker thinks of a file.
pub enum Validation {
    Valid,
    Invalid(String),
    /// There was nothing to check with.
    Unavailable,
}

pub type Validator = fn(&Path) -> Validation;

/// Ask the installed niri whether it would accept this file.
pub fn validate_with_niri(path: &Path) -> Validation {
    let output = Command::new("niri")
        .args(["validate", "-c"])
        .arg(path)
        .env("NO_COLOR", "1")
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => Validation::Valid,
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stderr).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stdout));
            Validation::Invalid(strip_ansi(&text))
        }
        Err(_) => Validation::Unavailable,
    }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
        } else if chars.next() == Some('[') {
            // Skip a CSI sequence up to its final letter.
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    out
}

#[derive(Debug)]
pub enum SaveError {
    /// Someone else changed the file since we read it.
    ChangedOnDisk,
    /// niri would refuse the new config.
    Rejected(String),
    Other(anyhow::Error),
}

impl<E: Into<anyhow::Error>> From<E> for SaveError {
    fn from(e: E) -> Self {
        SaveError::Other(e.into())
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::ChangedOnDisk => {
                write!(f, "Not saved: the config was changed outside nirikiri. Press r to reload it")
            }
            SaveError::Rejected(_) => write!(f, "Not saved: niri would reject this config"),
            SaveError::Other(e) => write!(f, "Not saved: {e:#}"),
        }
    }
}

/// Whether the saved config was checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Checked {
    ByNiri,
    No,
}

/// The config as last read from or written to disk.
pub struct ConfigDocument {
    text: String,
    doc: KdlDocument,
    path: PathBuf,
    /// What the file at `path` should still contain; `None` if it should not exist.
    on_disk: Option<String>,
}

impl ConfigDocument {
    pub fn load(location: &ConfigLocation) -> Result<Self> {
        let text = fs::read_to_string(&location.read)
            .with_context(|| format!("could not read {}", location.read.display()))?;
        let doc = edit::parse(&text).with_context(|| location.read.display().to_string())?;
        let on_disk = (location.read == location.write).then(|| text.clone());
        Ok(Self { text, doc, path: location.write.clone(), on_disk })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn doc(&self) -> &KdlDocument {
        &self.doc
    }

    /// Whether other files contribute settings that we do not read.
    pub fn has_includes(&self) -> bool {
        edit::find(&self.doc, "include").is_some()
    }

    /// Replace the config on disk. On any error both the file and `self` are left as they were.
    pub fn save(&mut self, text: String, validate: Validator) -> Result<Checked, SaveError> {
        let doc = edit::parse(&text).context("internal error: the edit produced a broken config")?;

        if read_optional(&self.path)? != self.on_disk {
            return Err(SaveError::ChangedOnDisk);
        }

        let dir = self.path.parent().context("config path has no parent directory")?;
        if self.on_disk.is_none() {
            fs::create_dir_all(dir)?;
        }

        // Check a copy in the config's own directory, so relative includes resolve.
        let candidate = TempFile::create(dir, &self.path, &text)?;
        let checked = match validate(&candidate.path) {
            Validation::Valid => Checked::ByNiri,
            Validation::Unavailable => Checked::No,
            Validation::Invalid(why) => {
                let temp = candidate.path.display().to_string();
                let why = why.replace(&temp, &self.path.display().to_string());
                return Err(SaveError::Rejected(why));
            }
        };
        drop(candidate);

        if let Some(old) = &self.on_disk {
            let original = with_suffix(&self.path, ".nirikiri-original");
            if !original.exists() {
                fs::write(&original, old).context("could not create a backup")?;
            }
            fs::write(with_suffix(&self.path, ".bak"), old).context("could not create a backup")?;
        }

        // Replace the file in one step. If the config is a symlink, keep it and replace its target.
        let target = fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        let target_dir = target.parent().context("config path has no parent directory")?;
        let temp = TempFile::create(target_dir, &target, &text)?;
        if let Ok(meta) = fs::metadata(&target) {
            fs::set_permissions(&temp.path, meta.permissions())?;
        }
        fs::rename(&temp.path, &target)
            .with_context(|| format!("could not replace {}", target.display()))?;

        self.on_disk = Some(text.clone());
        self.text = text;
        self.doc = doc;
        Ok(checked)
    }
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::read(path) {
        // Not being text any more is just another way of having changed.
        Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("could not read {}", path.display())),
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// A file that is deleted again unless it was renamed away.
struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn create(dir: &Path, like: &Path, text: &str) -> Result<Self> {
        let name = like.file_name().context("config path has no file name")?.to_string_lossy();
        let path = dir.join(format!(".{name}.nirikiri-{}", std::process::id()));
        let temp = Self { path };
        let mut file = fs::File::create(&temp.path)
            .with_context(|| format!("could not write in {}", dir.display()))?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(temp)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::testing::TestDir;

    fn valid(_: &Path) -> Validation {
        Validation::Valid
    }

    fn invalid(path: &Path) -> Validation {
        Validation::Invalid(format!("{} is bad", path.display()))
    }

    fn missing(_: &Path) -> Validation {
        Validation::Unavailable
    }

    #[test]
    fn save_replaces_the_file_and_keeps_the_first_original() {
        let dir = TestDir::new("save");
        let path = dir.write("config.kdl", "a 1\n");
        let mut config = ConfigDocument::load(&ConfigLocation::explicit(path.clone())).unwrap();

        assert_eq!(config.save("a 2\n".into(), valid).unwrap(), Checked::ByNiri);
        assert_eq!(config.save("a 3\n".into(), missing).unwrap(), Checked::No);

        assert_eq!(dir.read("config.kdl"), "a 3\n");
        assert_eq!(dir.read("config.kdl.bak"), "a 2\n");
        assert_eq!(dir.read("config.kdl.nirikiri-original"), "a 1\n");
        assert_eq!(dir.files().len(), 3, "temp files left behind: {:?}", dir.files());
    }

    #[test]
    fn rejected_configs_change_nothing() {
        let dir = TestDir::new("rejected");
        let path = dir.write("config.kdl", "a 1\n");
        let mut config = ConfigDocument::load(&ConfigLocation::explicit(path.clone())).unwrap();

        let Err(SaveError::Rejected(why)) = config.save("a 2\n".into(), invalid) else {
            panic!("expected a rejection");
        };
        assert_eq!(why, format!("{} is bad", path.display()));
        assert_eq!(config.text(), "a 1\n");
        assert_eq!(dir.read("config.kdl"), "a 1\n");
        assert_eq!(dir.files(), ["config.kdl"]);
    }

    #[test]
    fn outside_changes_are_not_overwritten() {
        let dir = TestDir::new("outside");
        let path = dir.write("config.kdl", "a 1\n");
        let mut config = ConfigDocument::load(&ConfigLocation::explicit(path.clone())).unwrap();

        dir.write("config.kdl", "b 1\n");
        assert!(matches!(config.save("a 2\n".into(), valid), Err(SaveError::ChangedOnDisk)));
        assert_eq!(dir.read("config.kdl"), "b 1\n");

        fs::remove_file(&path).unwrap();
        assert!(matches!(config.save("a 2\n".into(), valid), Err(SaveError::ChangedOnDisk)));
        assert!(!path.exists());
    }

    #[test]
    fn symlinks_and_permissions_survive() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new("symlink");
        fs::create_dir(dir.path.join("dotfiles")).unwrap();
        let target = dir.write("dotfiles/niri.kdl", "a 1\n");
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.path.join("config.kdl");
        std::os::unix::fs::symlink("dotfiles/niri.kdl", &link).unwrap();

        let mut config = ConfigDocument::load(&ConfigLocation::explicit(link.clone())).unwrap();
        config.save("a 2\n".into(), valid).unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(dir.read("dotfiles/niri.kdl"), "a 2\n");
        assert_eq!(fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn system_config_is_read_but_saved_as_user_config() {
        let dir = TestDir::new("system");
        let system = dir.write("system.kdl", "a 1\n");
        let user = dir.path.join("niri/config.kdl");
        let location = ConfigLocation::with_fallback(user.clone(), system.clone());
        assert_eq!(location, ConfigLocation { read: system, write: user.clone() });

        let mut config = ConfigDocument::load(&location).unwrap();
        config.save("a 2\n".into(), valid).unwrap();
        assert_eq!(dir.read("system.kdl"), "a 1\n");
        assert_eq!(dir.read("niri/config.kdl"), "a 2\n");

        let location = ConfigLocation::with_fallback(user.clone(), dir.path.join("system.kdl"));
        assert_eq!(location, ConfigLocation::explicit(user));
    }

    #[test]
    fn ansi_codes_are_removed() {
        assert_eq!(strip_ansi("\u{1b}[31mError\u{1b}[0m: x"), "Error: x");
    }
}
