//! Files for one test, in a folder that is gone after it.

use tempfile::TempDir;

pub struct TestFiles(TempDir);

impl Default for TestFiles {
    fn default() -> TestFiles {
        TestFiles(tempfile::tempdir().unwrap())
    }
}

impl TestFiles {
    pub fn with(name: &str, content: impl AsRef<[u8]>) -> TestFiles {
        let files = TestFiles::default();
        std::fs::write(files.path(name), content).unwrap();
        files
    }

    pub fn path(&self, name: &str) -> String {
        self.0.path().join(name).to_str().unwrap().to_string()
    }
}
