mod command;
use clap::{Parser, Subcommand};

use codecrafters_git::Git;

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
}

fn main() -> anyhow::Result<()> {
    let args = Args::try_parse()?;

    match args.command {
        Command::Init => {
            Git::init()?;
        }
        Command::CatFile {
            pretty_print,
            object_hash,
        } => {
            Git::cat_file(pretty_print, object_hash.as_str())?;
        }
    }

    Ok(())
}
