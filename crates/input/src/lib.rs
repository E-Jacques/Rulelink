//! Reading outside input within a size limit.
//!
//! Every input Rulelink reads from outside the process goes through here, so that each one is
//! bounded and refused the same way: [`text`] checks bytes already read (such as a line typed
//! in the terminal), [`read_file`] reads a file the person named.
//!
//! ```
//! assert_eq!(rulelink_input::text(b"hello".to_vec(), 16).as_deref(), Ok("hello"));
//! assert!(rulelink_input::text(vec![0xff], 16).is_err());
//! ```

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Why bytes are refused as text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// They are longer than `max` bytes.
    #[error("is larger than {} ({max} bytes)", size(*max))]
    TooLarge {
        /// Largest accepted size, in bytes.
        max: u64,
    },
    /// They are not UTF-8 text.
    #[error("is not UTF-8 text")]
    NotUtf8,
}

/// The bytes as text, if they are UTF-8 and at most `max` bytes long.
///
/// # Errors
/// [`TextError`] when they are too long or not UTF-8.
pub fn text(bytes: Vec<u8>, max: u64) -> Result<String, TextError> {
    if u64::try_from(bytes.len()).map_or(true, |len| len > max) {
        return Err(TextError::TooLarge { max });
    }
    String::from_utf8(bytes).map_err(|_| TextError::NotUtf8)
}

/// Why a file is not read.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// No file at the path.
    #[error("the file was not found")]
    NotFound,
    /// The file exists but cannot be opened.
    #[error("the file cannot be read: permission denied")]
    PermissionDenied,
    /// The path names a directory.
    #[error("it is a directory, not a file")]
    Directory,
    /// The file is too long or not text.
    #[error("the file {0}")]
    Text(TextError),
    /// Reading failed for another reason than the person's input, such as a disk error.
    #[error("the file cannot be read: {0}")]
    Io(std::io::Error),
}

impl FileError {
    /// Whether the person can fix it by changing the file or the path they named. Only
    /// [`Io`](Self::Io) is not theirs.
    #[must_use]
    pub fn is_input(&self) -> bool {
        !matches!(self, Self::Io(_))
    }
}

/// The text of the file at `path`, at most `max` bytes long.
///
/// # Errors
/// [`FileError`] when the file is missing, unreadable, a directory, too long or not UTF-8.
pub fn read_file(path: &Path, max: u64) -> Result<String, FileError> {
    // A file the person named but cannot open is their input; any other failure is not.
    let unreadable = |err: std::io::Error| match err.kind() {
        std::io::ErrorKind::NotFound => FileError::NotFound,
        std::io::ErrorKind::PermissionDenied => FileError::PermissionDenied,
        _ => FileError::Io(err),
    };
    let metadata = std::fs::metadata(path).map_err(unreadable)?;
    if metadata.is_dir() {
        return Err(FileError::Directory);
    }
    if metadata.len() > max {
        return Err(FileError::Text(TextError::TooLarge { max }));
    }
    // Bounded again while reading: the file may grow, or not report its size.
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(max.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    text(bytes, max).map_err(FileError::Text)
}

/// `max` in the largest unit that divides it, for messages: `2 MiB`, `64 KiB`, `10 bytes`.
fn size(max: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    const KIB: u64 = 1024;
    match max {
        0 => "0 bytes".to_owned(),
        m if m % MIB == 0 => format!("{} MiB", m / MIB),
        m if m % KIB == 0 => format!("{} KiB", m / KIB),
        m => format!("{m} bytes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_at_the_limit_is_kept_and_one_byte_more_is_refused() {
        assert_eq!(text(b"abcd".to_vec(), 4).as_deref(), Ok("abcd"));
        assert_eq!(
            text(b"abcde".to_vec(), 4),
            Err(TextError::TooLarge { max: 4 })
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_are_refused() {
        assert_eq!(text(vec![b'a', 0xff], 16), Err(TextError::NotUtf8));
    }

    #[test]
    fn the_limit_is_said_in_its_largest_unit() {
        assert_eq!(
            TextError::TooLarge {
                max: 2 * 1024 * 1024
            }
            .to_string(),
            "is larger than 2 MiB (2097152 bytes)"
        );
        assert_eq!(size(64 * 1024), "64 KiB");
        assert_eq!(size(10), "10 bytes");
    }

    #[test]
    fn a_file_is_refused_for_each_cause_its_reader_can_fix() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let path = dir.path().join("f.txt");
        assert!(matches!(read_file(&path, 8), Err(FileError::NotFound)));
        assert!(matches!(
            read_file(dir.path(), 8),
            Err(FileError::Directory)
        ));
        std::fs::write(&path, "123456789").unwrap_or_else(|e| panic!("{e}"));
        let too_large = read_file(&path, 8);
        assert!(matches!(
            too_large,
            Err(FileError::Text(TextError::TooLarge { max: 8 }))
        ));
        std::fs::write(&path, [0xff]).unwrap_or_else(|e| panic!("{e}"));
        assert!(matches!(
            read_file(&path, 8),
            Err(FileError::Text(TextError::NotUtf8))
        ));
        std::fs::write(&path, "fine").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(read_file(&path, 8).ok().as_deref(), Some("fine"));
        assert!(FileError::NotFound.is_input());
        assert!(!FileError::Io(std::io::Error::other("disk")).is_input());
    }
}
