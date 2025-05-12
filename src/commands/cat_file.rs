use crate::objects::{Kind, Object};
use anyhow::Context;

pub(crate) fn invoke(pretty_print: bool, object_hash: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        pretty_print,
        "mode must be given without -p, and we don't support mode"
    );

    let mut object = Object::read(object_hash, None).context("Parse blob object file")?;

    match object.kind {
        Kind::Blob => {
            let mut stdout = std::io::stdout().lock();
            let n = std::io::copy(&mut object.reader, &mut stdout)
                .context("write .git/objects file to stdout")?;

            anyhow::ensure!(
                n == object.expected_size,
                ".git/object file was not the expected size (expected: {}, actual: {n})",
                object.expected_size
            );
        }
        _ => anyhow::bail!("Can't print object of kind '{}'", object.kind),
    }

    Ok(())
}
