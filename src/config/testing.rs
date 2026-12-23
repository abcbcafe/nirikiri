//! Helpers for tests that need real files.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::document::{validate_with_niri, ConfigDocument, ConfigLocation, Validation};

/// A temporary directory, removed when dropped.
pub struct TestDir {
    pub path: PathBuf,
}

impl TestDir {
    pub fn new(name: &str) -> Self {
        // Tests run in parallel, so never use a directory twice
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir()
            .join(format!("nirikiri-test-{}-{count}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.path.join(name);
        fs::write(&path, text).unwrap();
        path
    }

    pub fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path.join(name)).unwrap()
    }

    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.path)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Load config text through a real file.
pub fn config(name: &str, text: &str) -> ConfigDocument {
    let dir = TestDir::new(name);
    let path = dir.write("config.kdl", text);
    ConfigDocument::load(&ConfigLocation::explicit(path)).unwrap()
}

/// Fail if the installed niri rejects this config. Does nothing where niri is not installed.
pub fn assert_niri_accepts(name: &str, text: &str) {
    let dir = TestDir::new(&format!("{name}-niri"));
    if let Validation::Invalid(why) = validate_with_niri(&dir.write("config.kdl", text)) {
        panic!("niri rejects this config:\n{text}\n{why}");
    }
}
