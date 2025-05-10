mod hash_writer;
use anyhow::{anyhow, Context, Error};
use sha1::Digest;
use std::fs;
use std::io::prelude::*;
use std::path::*;

pub enum Filetype {
    Blob,
}

impl TryFrom<&str> for Filetype {
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "blob" => Ok(Filetype::Blob),
            _ => Err(anyhow!("{value} is not a supported Filetype!")),
        }
    }

    type Error = anyhow::Error;
}

pub struct Git {}
impl Git {
    pub fn init() -> anyhow::Result<()> {
        fs::create_dir(".git")?;
        fs::create_dir(".git/objects")?;
        fs::create_dir(".git/refs")?;
        fs::write(".git/HEAD", "ref: refs/heads/main\n")?;
        println!("Initialized git directory");
        anyhow::Ok(())
    }

    pub fn cat_file(pretty_print: bool, object_hash: &str) -> anyhow::Result<()> {
        use flate2::read::ZlibDecoder;
        use std::ffi::CStr;
        use std::io::BufReader;

        anyhow::ensure!(
            pretty_print,
            "mode must be given without -p, and we don't support mode"
        );

        let mut reader = std::env::current_dir()
            .map(|cwd| {
                cwd.join(".git")
                    .join("objects")
                    .join(&object_hash[..2])
                    .join(&object_hash[2..])
            })
            .and_then(fs::File::open)
            .map(ZlibDecoder::new)
            .map(BufReader::new)
            .context("Open in .git/objects")?;

        let mut buffer = vec![];

        reader
            .read_until(0, &mut buffer)
            .context("Read header from .git/objects")?;

        let (ft, size) = CStr::from_bytes_with_nul(&buffer)
            .map_err(Error::from)
            .and_then(|h| h.to_str().map_err(Error::from))
            .and_then(|h| {
                h.split_once(' ').ok_or(anyhow::anyhow!(
                    ".git/objects file header did not start with a known type: '{h}'"
                ))
            })
            .and_then(|(ft, size)| {
                let ft = Filetype::try_from(ft)?;
                let size = size
                    .parse::<u64>()
                    .context(".git/objects file header has invalid size: {size}")?;

                Ok((ft, size))
            })?;

        let mut reader = reader.take(size);
        let mut stdout = std::io::stdout().lock();
        let n = match ft {
            Filetype::Blob => std::io::copy(&mut reader, &mut stdout)
                .context("Wrote .git/object file to stdout")?,
        };

        anyhow::ensure!(
            n == size,
            ".git/object file was not the expected size (expected: {size}, actual: {n})"
        );

        Ok(())
    }

    pub fn hash_file(write: bool, file: PathBuf) -> anyhow::Result<()> {
        fn write_blob<W>(file_path: &Path, writer: W) -> anyhow::Result<String>
        where
            W: Write,
        {
            use flate2::write::ZlibEncoder;
            use flate2::Compression;
            use hash_writer::HashWriter;

            let mut writer = HashWriter::new(ZlibEncoder::new(writer, Compression::default()));

            fs::metadata(file_path)
                .with_context(|| format!("stat {}", file_path.display()))
                .and_then(|s| write!(writer, "blob ").map(|_| s).map_err(Error::from))
                .and_then(|s| write!(writer, "{}\0", s.len()).map_err(Error::from))
                .and_then(|_| {
                    fs::File::open(file_path)
                        .with_context(|| format!("open {}", file_path.display()))
                })
                .and_then(|mut file| {
                    std::io::copy(&mut file, &mut writer).context("stream file into blob")
                })
                .and_then(|_| writer.writer.finish().map_err(Error::from))
                .map(|_| writer.hasher.finalize())
                .map(hex::encode)
        }

        let hash = if write {
            let tmp = "temporary";
            let mut hash = String::new();

            fs::File::create(tmp)
                .context("construct temporary file for blob")
                .and_then(|fh| write_blob(&file, fh).context("Write blob object"))
                .map(|val| hash = val)
                .map(|_| format!(".git/objects/{}/", &hash[..2]))
                .and_then(|s| fs::create_dir_all(s).context("create subdir of .git/objects"))
                .map(|_| format!(".git/objects/{}/{}", &hash[..2], &hash[2..]))
                .and_then(|s| fs::rename(tmp, s).context("Move blob file into objects!"))
                .map(|_| hash)?
        } else {
            write_blob(&file, std::io::sink()).context("write out blob object")?
        };

        println!("{hash}");
        Ok(())
    }
}
