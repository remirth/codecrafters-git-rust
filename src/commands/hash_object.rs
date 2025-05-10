use anyhow::{Context, Error};
use sha1::{Digest, Sha1};
use std::fs;
use std::io::prelude::*;
use std::path::*;

pub(crate) fn invoke(write: bool, file: PathBuf) -> anyhow::Result<()> {
    fn write_blob<W>(file_path: &Path, writer: W) -> anyhow::Result<String>
    where
        W: Write,
    {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;

        let mut writer = HashWriter::new(ZlibEncoder::new(writer, Compression::default()));

        fs::metadata(file_path)
            .with_context(|| format!("stat {}", file_path.display()))
            .and_then(|s| write!(writer, "blob ").map(|_| s).map_err(Error::from))
            .and_then(|s| write!(writer, "{}\0", s.len()).map_err(Error::from))
            .and_then(|_| {
                fs::File::open(file_path).with_context(|| format!("open {}", file_path.display()))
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
