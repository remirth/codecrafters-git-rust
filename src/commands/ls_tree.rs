use crate::objects::{Kind, Object};

use anyhow::{Context, Error};

use std::{
    ffi::CStr,
    io::{BufRead, Read, Write},
};

pub(crate) fn invoke(name_only: bool, tree_hash: &str) -> anyhow::Result<()> {
    let mut object = Object::read(tree_hash).context("parse out tree object file")?;
    if object.kind != Kind::Tree {
        anyhow::bail!("Cannot call ls on kind '{}'", object.kind);
    }

    let mut buf = vec![];
    let mut hashbuf = [0; 20];
    let mut stdout = std::io::stdout().lock();

    loop {
        buf.clear();
        let n = object
            .reader
            .read_until(0, &mut buf)
            .context("read next tree object entry")?;

        if n == 0 {
            break;
        }

        object
            .reader
            .read_exact(&mut hashbuf[..])
            .context("read tree entry object hash");

        let (mode, name) = CStr::from_bytes_with_nul(&buf)
            .context("Read bytes to CStr")
            .and_then(|str| {
                str.to_str()
                    .map_err(Error::from)
                    .context("Convert CStr to str")
            })
            .and_then(|str| {
                str.split_once(' ').ok_or(anyhow::anyhow!(format!(
                    "Tree entry has no file name '{str}'"
                )))
            })?;

        if !name_only {
            Ok(hashbuf)
                .map(hex::encode)
                .and_then(|hash| {
                    Object::read(hash.as_str())
                        .with_context(|| format!("read object for tree entry {hash}"))
                })
                .and_then(|object| {
                    write!(stdout, "{mode:0>6} {} {} ", object.kind, object.hash)
                        .context("write tree entry meta to stdout")
                        .map_err(Error::from)
                })?;
        }

        stdout
            .write_all(name.as_bytes())
            .context("Write tree entry name to stdout")?;

        writeln!(stdout, "").context("write newline to stdout")?;
    }

    Ok(())
}
