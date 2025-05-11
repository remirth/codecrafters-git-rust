use crate::objects::{Kind, Object};
use anyhow::Context;
use std::io::Cursor;

pub(crate) fn invoke(
    message: String,

    tree_hash: String,

    parent_hash: Option<String>,
) -> anyhow::Result<()> {
    let commit = format!(
        "tree {tree_hash}\n\
        {}\
        author Jakob Bergström <n.jakob.bergstrom@outlook.com> 1709990458 +0100\n\
        committer Jakob Bergström <n.jakob.bergstrom@outlook.com> 1709990458 +0100\n\
        \n\
        {message}\n",
        parent_hash
            .map(|h| format!("parent {h}\n"))
            .unwrap_or_default()
    );

    let hash = Object {
        kind: Kind::Commit,
        expected_size: commit.len() as u64,
        reader: Cursor::new(commit),
        hash: "".into(),
    }
    .write_to_objects()
    .context("write commit object")?;

    println!("{}", hex::encode(hash));
    Ok(())
}
