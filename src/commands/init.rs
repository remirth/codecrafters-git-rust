use std::{fs, path::PathBuf};

pub(crate) fn invoke(target_dir: Option<&PathBuf>) -> anyhow::Result<()> {
    let target_dir = match target_dir {
        Some(dir) => dir,
        None => &std::env::current_dir()?,
    };

    let git_dir = target_dir.join(".git");
    fs::create_dir(&git_dir)?;
    fs::create_dir(git_dir.join("objects"))?;
    fs::create_dir(git_dir.join("refs"))?;
    fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n")?;
    println!("Initialized git directory");
    Ok(())
}
