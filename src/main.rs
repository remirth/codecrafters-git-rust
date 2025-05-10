pub(crate) mod commands;
pub(crate) mod objects;
use clap::{Parser, Subcommand};

#[allow(unused_imports)]
use std::env;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    Init,
    CatFile {
        #[clap(short = 'p')]
        pretty_print: bool,
        object_hash: String,
    },
    HashObject {
        #[clap(short = 'w')]
        write: bool,
        file: std::path::PathBuf,
    },
}

fn main() -> anyhow::Result<()> {
    let args = Args::try_parse()?;

    match args.command {
        Command::Init => commands::init::invoke(),
        Command::CatFile {
            pretty_print,
            object_hash,
        } => commands::cat_file::invoke(pretty_print, object_hash.as_str()),
        Command::HashObject { write, file } => commands::hash_object::invoke(write, file),
    }?;

    Ok(())
}
