use anyhow::{anyhow, Context, Error};
use flate2::read::ZlibDecoder;
use std::fs;
use std::io::prelude::*;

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

impl Filetype {
    pub fn print(&self, buffer: &[u8]) -> anyhow::Result<()> {
        let mut stdout = std::io::stdout().lock();

        match self {
            Filetype::Blob => stdout.write_all(buffer)?,
        };

        Ok(())
    }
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
                    .parse::<usize>()
                    .context(".git/objects file header has invalid size: {size}")?;

                Ok((ft, size))
            })?;

        buffer.clear();
        buffer.resize(size, 0);

        reader
            .read_exact(&mut buffer[..])
            .context("read true contents of .git/objects file")?;

        let n = reader
            .read(&mut [0])
            .context("validate EOF in .git/object file")?;
        anyhow::ensure!(n == 0, ".git/object file had {n} trailing bytes");

        ft.print(&buffer)?;
        Ok(())
    }
}
