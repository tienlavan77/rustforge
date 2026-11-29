use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

use uuid::Uuid;

use super::model::ProjectMetadata;

pub const METADATA_PATH: &str = ".forgerust/project.json";

struct TemporaryFile(PathBuf);

impl TemporaryFile {
    /// Create a uniquely named temporary file in a directory.
    /// Tạo file tạm có tên duy nhất trong một thư mục.
    fn create_in(directory: &Path) -> io::Result<(Self, File)> {
        let path = directory.join(format!(".forgerust-{}.tmp", Uuid::new_v4()));
        let file = File::create_new(&path)?;
        Ok((Self(path), file))
    }
}

impl Drop for TemporaryFile {
    /// Remove the temporary file when its guard is dropped.
    /// Xóa file tạm khi guard bị drop.
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Verify that a project root can be read, written and read back.
/// Kiểm tra root project có thể đọc, ghi và đọc lại dữ liệu hay không.
pub(super) fn check_root(root: &Path) -> io::Result<()> {
    fs::read_dir(root)?.next().transpose()?;
    let (probe, mut file) = TemporaryFile::create_in(root)?;
    file.write_all(b"ForgeRust")?;
    drop(file);
    if fs::read(&probe.0)? != b"ForgeRust" {
        return Err(io::Error::other("Could not verify root write"));
    }
    fs::remove_file(&probe.0)
}

pub(super) struct StagedMetadata {
    temporary: TemporaryFile,
    destination: PathBuf,
    file: File,
}

impl StagedMetadata {
    /// Prepare the metadata directory and a temporary metadata file.
    /// Chuẩn bị thư mục metadata và file metadata tạm.
    pub fn prepare(root: &Path) -> io::Result<Self> {
        let destination = root.join(METADATA_PATH);
        let directory = root.join(".forgerust");
        match fs::create_dir(&directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        if !fs::symlink_metadata(&directory)?.is_dir() {
            return Err(io::Error::other(".forgerust must be a real directory"));
        }
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let (temporary, file) = TemporaryFile::create_in(&directory)?;
        Ok(Self {
            temporary,
            destination,
            file,
        })
    }

    /// Serialize, verify and publish project metadata without overwriting an existing file.
    /// Serialize, kiểm tra và publish metadata mà không ghi đè file có sẵn.
    pub fn publish(mut self, project: &ProjectMetadata) -> io::Result<()> {
        serde_json::to_writer_pretty(&mut self.file, project)?;
        self.file.write_all(b"\n")?;
        self.file.sync_all()?;
        drop(self.file);

        let saved: ProjectMetadata = serde_json::from_reader(File::open(&self.temporary.0)?)?;
        if &saved != project {
            return Err(io::Error::other("Could not verify project metadata"));
        }

        // Publish the complete file atomically without replacing an existing file.
        fs::hard_link(&self.temporary.0, &self.destination)
    }
}
