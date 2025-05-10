use crate::objects::{Kind, Object};
use anyhow::{anyhow, Context, Error};
use std::fs;

pub(crate) fn invoke() -> anyhow::Result<()> {
    fs::create_dir(".git")?;
    fs::create_dir(".git/objects")?;
    fs::create_dir(".git/refs")?;
    fs::write(".git/HEAD", "ref: refs/heads/main\n")?;
    println!("Initialized git directory");
    Ok(())
}
