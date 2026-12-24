//! Reads the app out of the NSIS installer that carries it. electron-builder stores the app as a
//! 7z archive, uncompressed inside the installer and with every file compressed on its own, so
//! one changed file can be unpacked without the rest.

use rayon::prelude::*;
use sevenz_rust2::{Archive, BlockDecoder, Password};
<<<<<<< HEAD
use std::collections::HashSet;
=======
>>>>>>> origin/main
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SIGNATURE: [u8; 6] = [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c];
const START_HEADER: u64 = 32;
/// Files above this are worth more than one decoder thread.
const LARGE: u64 = 8 * 1024 * 1024;

/// The archive's bytes inside the installer, read as a file of their own.
struct Slice {
    file: File,
    start: u64,
    len: u64,
    at: u64,
}

impl Slice {
    fn open(installer: &Path, start: u64, len: u64) -> io::Result<Self> {
        let mut file = File::open(installer)?;
        file.seek(SeekFrom::Start(start))?;
        Ok(Self {
            file,
            start,
            len,
            at: 0,
        })
    }
}

impl Read for Slice {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.at);
        let wanted = left.min(buffer.len() as u64) as usize;
        let read = self.file.read(&mut buffer[..wanted])?;
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Slice {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.len.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        self.file.seek(SeekFrom::Start(self.start + self.at))?;
        Ok(self.at)
    }
}

pub struct Package {
    installer: PathBuf,
    start: u64,
    len: u64,
    archive: Archive,
    pub files: Vec<PackedFile>,
}

pub struct PackedFile {
    /// Relative to the install folder.
    pub path: PathBuf,
    pub size: u64,
    crc: u32,
    block: Option<usize>,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

fn decoding(error: sevenz_rust2::Error) -> io::Error {
    // Keep the system's own error, such as a full disk, which the exit code is chosen from.
    match error {
        sevenz_rust2::Error::Io(error, _) => error,
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

/// An archive names its files, so a name that would leave the install folder is refused.
fn relative(name: &str) -> io::Result<PathBuf> {
    let parts: Vec<&str> = name.split(['/', '\\']).collect();
    if name.contains(':') || parts.iter().any(|part| matches!(*part, "" | "." | "..")) {
        return Err(invalid("a file name leaves the install folder"));
    }
    Ok(parts.iter().collect())
}

/// Finds the archive by its signature and checksummed start header, and returns where it is.
fn locate(installer: &Path) -> io::Result<(u64, u64)> {
    let mut file = File::open(installer)?;
    let total = file.metadata()?.len();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut offset = 0u64;
    while offset + START_HEADER <= total {
        file.seek(SeekFrom::Start(offset))?;
        let wanted = buffer.len().min((total - offset) as usize);
        file.read_exact(&mut buffer[..wanted])?;
        let window = &buffer[..wanted];
        for at in 0..=wanted.saturating_sub(START_HEADER as usize) {
            if window[at..].starts_with(&SIGNATURE) {
                let header = &window[at..at + START_HEADER as usize];
                let start = offset + at as u64;
                if let Some(len) = archive_len(header) {
                    if start.checked_add(len).is_some_and(|end| end <= total) {
                        return Ok((start, len));
                    }
                }
            }
        }
        if offset + wanted as u64 == total {
            break;
        }
        // Overlap, so that a header across two reads is found.
        offset += wanted as u64 - (START_HEADER - 1);
    }
    Err(invalid("the installer holds no app"))
}

fn archive_len(header: &[u8]) -> Option<u64> {
    let expected = u32::from_le_bytes(header[8..12].try_into().ok()?);
    if crc32fast::hash(&header[12..32]) != expected {
        return None;
    }
    let offset = u64::from_le_bytes(header[12..20].try_into().ok()?);
    let size = u64::from_le_bytes(header[20..28].try_into().ok()?);
    START_HEADER.checked_add(offset)?.checked_add(size)
}

impl Package {
    pub fn open(installer: &Path) -> io::Result<Self> {
        let (start, len) = locate(installer)?;
        let mut slice = Slice::open(installer, start, len)?;
        let archive = Archive::read(&mut slice, &Password::empty()).map_err(decoding)?;
        let mut files = Vec::new();
        for (index, entry) in archive.files.iter().enumerate() {
            if entry.is_directory() {
                continue;
            }
            if entry.has_stream() && !entry.has_crc {
                return Err(invalid("a packed file has no checksum"));
            }
            files.push(PackedFile {
                path: relative(entry.name())?,
                size: entry.size(),
                crc: entry.crc as u32,
                block: archive.stream_map.file_block_index[index],
            });
        }
        if files.is_empty() {
            return Err(invalid("the installer holds no files"));
        }
        Ok(Self {
            installer: installer.to_path_buf(),
            start,
            len,
            archive,
            files,
        })
    }

    /// The files that `root` lacks or holds with other bytes.
    pub fn changed(&self, root: &Path) -> Vec<&PackedFile> {
        self.files
            .par_iter()
            .filter(|file| !matches(&root.join(&file.path), file))
            .collect()
    }

<<<<<<< HEAD
    /// The `files` that `target` does not hold yet. Whatever else it holds, such as the files of a
    /// version that was never installed or one whose unpacking was cut short, is removed.
    pub fn missing<'a>(&self, files: &[&'a PackedFile], target: &Path) -> Vec<&'a PackedFile> {
        let (ready, missing): (Vec<&PackedFile>, Vec<_>) = files
            .par_iter()
            .partition(|file| matches(&target.join(&file.path), file));
        let ready: HashSet<PathBuf> = ready.iter().map(|file| target.join(&file.path)).collect();
        remove_others(target, &ready);
        missing
    }

=======
>>>>>>> origin/main
    /// Unpacks `files` below `target`, each checked against the archive's checksum and flushed
    /// to disk before it counts. `written` is told about bytes as they land.
    pub fn unpack(
        &self,
        files: &[&PackedFile],
        target: &Path,
        written: &(dyn Fn(u64) + Sync),
    ) -> io::Result<()> {
        let threads = std::thread::available_parallelism().map_or(1, |count| count.get() as u32);
        files.par_iter().try_for_each(|file| {
            let path = target.join(&file.path);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut output = File::create(&path)?;
            if let Some(block) = file.block {
                let mut source = Slice::open(&self.installer, self.start, self.len)?;
                let password = Password::empty();
                BlockDecoder::new(
                    if file.size > LARGE { threads } else { 1 },
                    block,
                    &self.archive,
                    &password,
                    &mut source,
                )
                .for_each_entries(&mut |_, reader| {
                    copy(reader, &mut output, written)?;
                    Ok(true)
                })
                .map_err(decoding)?;
            }
            output.sync_all()?;
            if output.metadata()?.len() != file.size {
                return Err(invalid("a file unpacked to the wrong size"));
            }
            Ok(())
        })
    }
}

<<<<<<< HEAD
fn remove_others(folder: &Path, keep: &HashSet<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            remove_others(&path, keep);
        } else if !keep.contains(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

=======
>>>>>>> origin/main
fn copy(
    reader: &mut dyn Read,
    output: &mut File,
    written: &(dyn Fn(u64) + Sync),
) -> io::Result<()> {
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        output.write_all(&buffer[..read])?;
        written(read as u64);
    }
}

fn matches(path: &Path, packed: &PackedFile) -> bool {
    let same = || -> io::Result<bool> {
        if fs::symlink_metadata(path)?.len() != packed.size {
            return Ok(false);
        }
        let mut file = File::open(path)?;
        let mut hash = crc32fast::Hasher::new();
        let mut buffer = vec![0u8; 1024 * 1024];
        loop {
            let read = file.read(&mut buffer)?;
            if read == 0 {
                return Ok(packed.block.is_none() || hash.finalize() == packed.crc);
            }
            hash.update(&buffer[..read]);
        }
    };
    same().unwrap_or(false)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use sevenz_rust2::ArchiveWriter;

    /// An installer the way electron-builder makes one: a program, the archive, then NSIS's tail.
    pub fn installer(path: &Path, files: &[(&str, &[u8])]) {
        let archive = path.with_extension("7z");
        let mut writer = ArchiveWriter::create(&archive).unwrap();
        for (name, bytes) in files {
            writer
                .push_archive_entry(sevenz_rust2::ArchiveEntry::new_file(name), Some(*bytes))
                .unwrap();
        }
        writer.finish().unwrap();
        let mut bytes =
            b"MZ a program that mentions 7z\xbc\xaf\x27\x1c without holding one there".to_vec();
        bytes.extend(vec![7u8; 1024 * 1024 - 40]);
        bytes.extend(fs::read(&archive).unwrap());
        bytes.extend(b"tail");
        fs::write(path, bytes).unwrap();
        fs::remove_file(archive).unwrap();
    }

    #[test]
    fn only_changed_files_are_unpacked() {
        let dir = crate::scratch("package-changed");
        let setup = dir.join("setup.exe");
        installer(
            &setup,
            &[
                ("app.exe", b"new"),
                ("resources/same", b"same"),
                ("empty", b""),
            ],
        );
        let root = dir.join("root");
        fs::create_dir_all(root.join("resources")).unwrap();
        fs::write(root.join("app.exe"), "old").unwrap();
        fs::write(root.join("resources/same"), "same").unwrap();
        let package = Package::open(&setup).unwrap();
        let changed = package.changed(&root);
        let mut names: Vec<_> = changed.iter().map(|file| file.path.clone()).collect();
        names.sort();
        assert_eq!(names, [PathBuf::from("app.exe"), PathBuf::from("empty")]);
        package
            .unpack(&changed, &dir.join("next"), &|_| {})
            .unwrap();
        assert_eq!(fs::read(dir.join("next/app.exe")).unwrap(), b"new");
        assert_eq!(fs::read(dir.join("next/empty")).unwrap(), b"");
        assert!(!dir.join("next/resources").exists());
    }

    #[test]
<<<<<<< HEAD
    fn unpacking_goes_on_from_what_is_there_and_whole() {
        let dir = crate::scratch("package-missing");
        let (setup, next) = (dir.join("setup.exe"), dir.join("next"));
        installer(
            &setup,
            &[
                ("whole", b"whole"),
                ("cut", b"cut short"),
                ("none", b"none"),
            ],
        );
        fs::create_dir_all(next.join("old")).unwrap();
        fs::write(next.join("whole"), "whole").unwrap();
        fs::write(next.join("cut"), "cut").unwrap();
        fs::write(next.join("old/version"), "of another version").unwrap();
        let package = Package::open(&setup).unwrap();
        let mut missing: Vec<_> = package
            .missing(&package.changed(&dir.join("root")), &next)
            .iter()
            .map(|file| file.path.clone())
            .collect();
        missing.sort();
        assert_eq!(missing, [PathBuf::from("cut"), PathBuf::from("none")]);
        assert!(next.join("whole").exists());
        assert!(!next.join("old/version").exists());
    }

    #[test]
=======
>>>>>>> origin/main
    fn damaged_bytes_are_refused() {
        let dir = crate::scratch("package-damaged");
        let setup = dir.join("setup.exe");
        installer(&setup, &[("app.exe", &[9u8; 4096])]);
        let (start, _) = locate(&setup).unwrap();
        let mut bytes = fs::read(&setup).unwrap();
        bytes[start as usize + 40] ^= 0xff;
        fs::write(&setup, bytes).unwrap();
        let package = Package::open(&setup).unwrap();
        let changed = package.changed(&dir.join("root"));
        assert!(package
            .unpack(&changed, &dir.join("next"), &|_| {})
            .is_err());
    }

    #[test]
    fn names_cannot_leave_the_install_folder() {
        for name in ["../x", "a/../../x", "/x", "C:\\x", "C:x", "", "a:stream"] {
            assert!(relative(name).is_err(), "{name}");
        }
        assert_eq!(
            relative("a\\b/c").unwrap(),
            PathBuf::from("a").join("b").join("c")
        );
    }
}
