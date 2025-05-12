use anyhow::Context;
use std::cmp::Ordering;
use std::fs;
use std::io::Cursor;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::objects::{Kind, Object};
pub(crate) fn invoke() -> anyhow::Result<()> {
    let Some(hash) = write_tree_for(Path::new(".")).context("construct root tree object")? else {
        anyhow::bail!("asked to make tree object for empty tree");
    };

    println!("{}", hex::encode(hash));

    Ok(())
}

struct TreeNode {
    pub entry: std::fs::DirEntry,
    pub name: Box<str>,
    pub mode: Box<str>,
    pub meta: std::fs::Metadata,
}

impl TreeNode {
    pub(crate) fn new(
        entry: std::fs::DirEntry,
        name: Box<str>,
        meta: std::fs::Metadata,
    ) -> TreeNode {
        let mode: Box<str> = if meta.is_dir() {
            "40000"
        } else if meta.is_symlink() {
            "120000"
        } else if (meta.permissions().mode() & 0o111) != 0 {
            // has at least one executable bit set
            "100755"
        } else {
            "100644"
        }
        .into();

        TreeNode {
            entry,
            name,
            meta,
            mode,
        }
    }
}

fn write_tree_for(path: &Path) -> anyhow::Result<Option<[u8; 20]>> {
    let mut dir =
        fs::read_dir(path).with_context(|| format!("open directory {}", path.display()))?;

    let mut entries = dir.try_fold(
        Vec::with_capacity(dir.size_hint().1.unwrap_or(10)),
        |mut acc, entry| {
            let entry =
                entry.with_context(|| format!("bad directory entry in {}", path.display()))?;
            let meta = entry.metadata().context("metadata for directory entry")?;
            let name: Box<str> = entry
                .file_name()
                .to_str()
                .ok_or(anyhow::anyhow!(
                    "Failed to convert file name to string slice"
                ))?
                .into();

            acc.push(TreeNode::new(entry, name, meta));

            anyhow::Ok(acc)
        },
    )?;

    fn get_byte_at(node: &TreeNode, len: usize) -> Option<u8> {
        return if let Some(c) = node.name.as_bytes().get(len).copied() {
            Some(c)
        } else if node.meta.is_dir() {
            Some(b'/')
        } else {
            None
        };
    }

    entries.sort_unstable_by(|a, b| {
        let common_len = std::cmp::min(a.name.len(), b.name.len());
        let cmp = match a.name[..common_len].cmp(&b.name[..common_len]) {
            Ordering::Equal => None,
            o => Some(o),
        };

        if let Some(cmp) = cmp {
            return cmp;
        };

        if a.name.len() == b.name.len() {
            return Ordering::Equal;
        };

        let c1 = get_byte_at(&a, common_len);
        let c2 = get_byte_at(&b, common_len);

        c1.cmp(&c2)
    });

    let tree_object =
        entries
            .iter()
            .try_fold(Vec::with_capacity(entries.len()), |mut acc, node| {
                if node.name.as_bytes() == ".git".as_bytes() {
                    return anyhow::Ok(acc);
                }

                let path = node.entry.path();

                let hash = if node.meta.is_dir() {
                    let Some(hash) = write_tree_for(&path)? else {
                        return Ok(acc);
                    };

                    hash
                } else {
                    let mut hash = None;
                    let tmp = "temporary";

                    fs::File::create(tmp)
                        .context("construct temporary file for blob")
                        .and_then(|fh| Object::from_file(&path)?.write(fh))
                        .inspect(|val| hash = Some(val.clone()))
                        .map(hex::encode)
                        .and_then(|hash_hex| {
                            fs::create_dir_all(format!(".git/objects/{}/", &hash_hex[..2]))
                                .map(|_| hash_hex)
                                .map_err(anyhow::Error::from)
                        })
                        .and_then(|hash_hex| {
                            std::fs::rename(
                                tmp,
                                format!(".git/objects/{}/{}", &hash_hex[..2], &hash_hex[2..]),
                            )
                            .context("move blob file into .git/objects")
                        })
                        .and_then(|_| hash.ok_or(anyhow::anyhow!("Hash is None!")))?
                };

                acc.extend(node.mode.as_bytes());
                acc.push(b' ');
                acc.extend(node.name.as_bytes());
                acc.push(0);
                acc.extend(hash);

                Ok(acc)
            })?;

    if tree_object.is_empty() {
        Ok(None)
    } else {
        Ok(Some(
            Object {
                kind: Kind::Tree,
                hash: "".into(),
                expected_size: tree_object.len() as u64,
                reader: Cursor::new(tree_object),
            }
            .write_to_objects(None)
            .context("write tree object")?,
        ))
    }
}
