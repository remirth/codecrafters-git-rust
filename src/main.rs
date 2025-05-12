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
    LsTree {
        #[clap(long)]
        name_only: bool,
        tree_hash: String,
    },
    WriteTree,
    CommitTree {
        #[clap(short = 'm')]
        message: String,
        #[clap(short = 'p')]
        parent_hash: Option<String>,
        tree_hash: String,
    },
    Clone {
        url: String,
        target_dir: String,
    },
}

fn main() -> anyhow::Result<()> {
    let args = Args::try_parse()?;

    match args.command {
        Command::Init => commands::init::invoke(None),
        Command::CatFile {
            pretty_print,
            object_hash,
        } => commands::cat_file::invoke(pretty_print, object_hash.as_str()),
        Command::HashObject { write, file } => commands::hash_object::invoke(write, file),
        Command::LsTree {
            name_only,
            tree_hash,
        } => commands::ls_tree::invoke(name_only, &tree_hash),
        Command::WriteTree => commands::write_tree::invoke(),
        Command::CommitTree {
            message,
            parent_hash,
            tree_hash,
        } => commands::commit_tree::invoke(
            message.as_ref(),
            tree_hash.as_ref(),
            parent_hash.as_deref(),
            None,
        ),
        Command::Clone { url, target_dir } => {
            commands::clone::invoke(url.as_ref(), target_dir.as_ref())
        }
    }?;

    Ok(())
}
