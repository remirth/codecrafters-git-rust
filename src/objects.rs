use anyhow::{anyhow, Context, Error};
use sha1::{Digest, Sha1};
use std::fmt;
use std::fs;
use std::io::prelude::*;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Blob,
    Tree,
    Commit,
    Tag,
}

impl TryFrom<&str> for Kind {
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "blob" => Ok(Kind::Blob),
            "tree" => Ok(Kind::Tree),
            "commit" => Ok(Kind::Commit),
            "tag" => Ok(Kind::Tag),
            _ => Err(anyhow!("{value} is not a supported Kind!")),
        }
    }

    type Error = anyhow::Error;
}

impl TryFrom<u8> for Kind {
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Kind::Commit),
            2 => Ok(Kind::Tree),
            3 => Ok(Kind::Blob),
            4 => Ok(Kind::Tag),
            _ => Err(anyhow!("{value} is not a supported Kind!")),
        }
    }

    type Error = anyhow::Error;
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Kind::Blob => write!(f, "blob"),
            Kind::Tree => write!(f, "tree"),
            Kind::Tag => write!(f, "tag"),
            Kind::Commit => write!(f, "commit"),
        }
    }
}

pub(crate) struct Object<R> {
    pub(crate) kind: Kind,
    pub(crate) expected_size: u64,
    pub(crate) reader: R,
    pub(crate) hash: Box<str>,
}

impl Object<()> {
    pub(crate) fn read(
        hash: &str,
        target_dir: Option<&PathBuf>,
    ) -> anyhow::Result<Object<impl BufRead>> {
        use flate2::read::ZlibDecoder;
        use std::ffi::CStr;
        use std::io::BufReader;

        let target_dir = match target_dir {
            Some(dir) => dir,
            None => &std::env::current_dir()?,
        };

        let mut reader = Ok(target_dir)
            .map(|cwd| {
                cwd.join(".git")
                    .join("objects")
                    .join(&hash[..2])
                    .join(&hash[2..])
            })
            .and_then(fs::File::open)
            .map(ZlibDecoder::new)
            .map(BufReader::new)
            .context("Open in .git/objects")?;

        let mut buffer = vec![];

        reader
            .read_until(0, &mut buffer)
            .context("Read header from .git/objects")?;

        let (kind, size) = CStr::from_bytes_with_nul(&buffer)
            .map_err(Error::from)
            .and_then(|h| h.to_str().map_err(Error::from))
            .and_then(|h| {
                h.split_once(' ').ok_or(anyhow::anyhow!(
                    ".git/objects file header did not start with a known type: '{h}'"
                ))
            })
            .and_then(|(ft, size)| {
                let kind = Kind::try_from(ft)?;
                let size = size
                    .parse::<u64>()
                    .context(".git/objects file header has invalid size: {size}")?;

                Ok((kind, size))
            })?;

        let reader = reader.take(size);
        Ok(Object {
            kind,
            reader,
            hash: hash.into(),
            expected_size: size,
        })
    }

    pub(crate) fn from_file(file: impl AsRef<Path>) -> anyhow::Result<Object<impl Read>> {
        let file = file.as_ref();
        let stat = std::fs::metadata(file).with_context(|| format!("stat {}", file.display()))?;
        // TODO: technically there's a race here if the file changes between stat and write
        let fh = std::fs::File::open(file).with_context(|| format!("open {}", file.display()))?;

        Ok(Object {
            kind: Kind::Blob,
            expected_size: stat.len(),
            reader: fh,
            hash: Object::hex_from_file_path(file)?,
        })
    }

    fn hex_from_file_path(file: &Path) -> anyhow::Result<Box<str>> {
        let dirname = file.parent().and_then(|s| s.to_str()).ok_or_else(|| {
            anyhow!(format!(
                "Failed to get dirname of filepath: '{}'",
                file.to_string_lossy()
            ))
        })?;

        let filename = file.file_name().and_then(|s| s.to_str()).ok_or_else(|| {
            anyhow!(format!(
                "Failed to get filename of filepath: '{}'",
                file.to_string_lossy()
            ))
        })?;

        Ok(format!("{dirname}{filename}").into_boxed_str())
    }
}

impl<R> Object<R>
where
    R: Read,
{
    pub(crate) fn write(mut self, writer: impl Write) -> anyhow::Result<[u8; 20]> {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;

        let mut writer = anyhow::Ok(writer)
            .map(|w| ZlibEncoder::new(w, Compression::default()))
            .map(HashWriter::new)?;

        write!(writer, "{} {}\0", self.kind, self.expected_size)
            .map_err(anyhow::Error::from)
            .and_then(|_| {
                std::io::copy(&mut self.reader, &mut writer).context("stream file into blob")
            })
            .and_then(|_| writer.writer.finish().map_err(Error::from))
            .map(|_| writer.hasher.finalize())
            .map(|hash| hash.into())
    }

    pub(crate) fn write_to_objects(self, target_dir: Option<&PathBuf>) -> anyhow::Result<[u8; 20]> {
        let tmp = "temporary";
        let mut hash = None;

        let target_dir = match target_dir {
            Some(dir) => dir,
            None => &std::env::current_dir()?,
        };

        let object_dir = target_dir.join(".git").join("objects");

        fs::File::create(tmp)
            .context("construct temporary file for object")
            .and_then(|fh| self.write(fh).context("Write object"))
            .inspect(|val| {
                hash = Some(*val);
            })
            .map(hex::encode)
            .map(|hash_hex| (object_dir.join(&hash_hex[..2]), hash_hex))
            .and_then(|(dir, hash_hex)| {
                fs::create_dir_all(dir)
                    .context("create subdir of .git/objects")
                    .map(|_| hash_hex)
            })
            .map(|hash_hex| object_dir.join(&hash_hex[..2]).join(&hash_hex[2..]))
            .and_then(|s| fs::rename(tmp, s).context("Move blob file into objects!"))
            .and_then(|_| hash.ok_or(anyhow!("Somehow, hex is None!")))
    }
}

pub struct HashWriter<W> {
    pub writer: W,
    pub hasher: Sha1,
}

impl<W> Write for HashWriter<W>
where
    W: Write,
{
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.writer.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}

impl<W> HashWriter<W>
where
    W: Write,
{
    pub fn new(writer: W) -> Self {
        HashWriter {
            writer,
            hasher: Sha1::new(),
        }
    }
}
