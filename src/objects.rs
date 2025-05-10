use anyhow::{anyhow, Context, Error};
use std::fmt;
use std::fs;
use std::io::prelude::*;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Blob,
    Tree,
    Commit,
}

impl TryFrom<&str> for Kind {
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "blob" => Ok(Kind::Blob),
            "tree" => Ok(Kind::Tree),
            "commit" => Ok(Kind::Commit),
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
    pub(crate) fn read(hash: &str) -> anyhow::Result<Object<impl BufRead>> {
        use flate2::read::ZlibDecoder;
        use std::ffi::CStr;
        use std::io::BufReader;

        let mut reader = std::env::current_dir()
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
            hash: hash.to_owned().into_boxed_str(),
            expected_size: size,
        })
    }
}
