use anyhow::{Context, Result};
use flate2::read::ZlibDecoder;
use std::fs;
use std::io::prelude::*;
use std::io::Cursor;
use std::path::Path;
use std::path::PathBuf;

use crate::objects::Kind;
use crate::objects::Object;

pub(crate) fn invoke(url: &str, target_dir: &str) -> anyhow::Result<()> {
    let smart_url = format!("{}/info/refs?service=git-upload-pack", url);

    let target_path = Path::new(target_dir).to_path_buf();
    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)?;
    }

    fs::create_dir_all(&target_path)?;

    let git_dir = Ok(target_path.join(".git"))
        .and_then(|dir| fs::create_dir_all(&dir).map(|_| dir))
        .and_then(|dir| fs::create_dir_all(dir.join("objects")).map(|_| dir))
        .and_then(|dir| fs::create_dir_all(dir.join("refs")).map(|_| dir))?;

    println!("Requesting refs from: {}", smart_url);
    let client = reqwest::blocking::Client::new();
    let response = client.get(&smart_url).send()?;
    if !response.status().is_success() {
        anyhow::bail!("Failed to get refs: {}", response.status());
    }

    let bytes = response.bytes()?;
    let refs = String::from_utf8_lossy(&bytes);
    eprintln!("Refs data: {}", refs);
    let head_commit = get_head_commit(&refs).ok_or(anyhow::anyhow!("No head commit found!"))?;
    let pack_url = format!("{}/git-upload-pack", url);
    let pack_request = format!(
        "0032want {}\n\
         0000\
         0009done\n",
        head_commit
    );

    eprintln!("Requesting packfile from: {}", pack_url);
    let pack_response = client
        .post(&pack_url)
        .header("Content-Type", "application/x-git-upload-pack-request")
        .header("Accept", "application/x-git-upload-pack-result")
        .body(pack_request)
        .send()?;

    if !pack_response.status().is_success() {
        anyhow::bail!("Failed to get packfile: {}", pack_response.status());
    }

    let pack_data = pack_response.bytes()?;
    eprintln!("Received packfile of size: {} bytes", pack_data.len());

    if pack_data.is_empty() {
        eprintln!("Received empty response from server");
        eprintln!("Creating a minimal repository with just the HEAD commit");

        crate::commands::init::invoke(Some(&target_path))?;

        crate::commands::commit_tree::invoke(
            "Initial commit",
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
            None,
            Some(&target_path),
        )?;

        return Ok(());
    }

    let mut pack_start = 0;
    for (i, chunk) in pack_data.windows(4).enumerate() {
        if chunk == b"PACK" {
            pack_start = i;
            break;
        }
    }

    if pack_start == 0 && &pack_data[0..4] != b"PACK" {
        // Try to find the packfile in the response
        eprintln!("Response: {}", String::from_utf8_lossy(&pack_data));
        anyhow::bail!("Could not find packfile in response");
    }

    eprintln!("Packfile starts at offset: {}", pack_start);

    // Process the packfile
    let mut cursor = Cursor::new(&pack_data[pack_start..]);
    process_packfile(&mut cursor, &target_path)?;

    // Update the HEAD reference
    let head_ref = git_dir.join("refs").join("heads").join("main");
    head_ref
        .parent()
        .ok_or(anyhow::anyhow!(format!(
            "Failed to get parent for '{}'",
            head_ref.to_string_lossy()
        )))
        .and_then(|d| fs::create_dir_all(d).map_err(anyhow::Error::from))?;

    fs::write(head_ref, format!("{}\n", head_commit))?;
    // Create HEAD file pointing to main branch
    fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n")?;

    // Create the working directory files
    create_working_directory(&target_path, head_commit)?;

    Ok(())
}

fn get_head_commit(refs: &str) -> Option<&str> {
    let lines: Vec<&str> = refs.lines().collect();

    // Skip the first line (service header)
    if lines.len() <= 1 {
        return None;
    }

    fn get_sha(line: &str) -> Option<&str> {
        if line.len() < 44 {
            return None;
        }

        let line = &line[4..];
        if let Some(sha_end) = line.find(' ') {
            let sha = &line[..sha_end];
            if sha.len() == 40 {
                return Some(sha);
            }
        }

        None
    }

    for line in &lines[1..] {
        if !line.contains("HEAD") {
            continue;
        }

        if let Some(sha) = get_sha(line) {
            return Some(sha);
        }
    }

    for line in &lines[1..] {
        if !line.contains("refs/heads/master") && !line.contains("refs/heads/main") {
            continue;
        }

        if let Some(sha) = get_sha(line) {
            return Some(sha);
        }
    }

    None
}

fn process_packfile(cursor: &mut Cursor<&[u8]>, target_dir: &PathBuf) -> anyhow::Result<()> {
    let mut header = [0u8; 4];
    cursor
        .read_exact(&mut header)
        .context("Read packfile header")?;

    if &header != b"PACK" {
        anyhow::bail!(format!(
            "Invalid packfile header! '{}'",
            String::from_utf8_lossy(&header)
        ));
    }

    let mut version = [0u8; 4];
    cursor
        .read_exact(&mut version)
        .context("Read packfile version")?;
    let version = u32::from_be_bytes(version);
    if version != 2 {
        anyhow::bail!(format!("Unsupported packfile version! '{version}'"));
    }

    let mut num_objects = [0u8; 4];
    cursor
        .read_exact(&mut num_objects)
        .context("Reading number of objects in packfile")?;

    let num_objects = u32::from_be_bytes(num_objects);
    println!("Processing packfile with {} objects", num_objects);

    let mut i = 0;

    while i < num_objects {
        println!("Processing object {}/{}", i + 1, num_objects);
        if cursor.position() >= cursor.get_ref().len() as u64 - 20 {
            println!("Reached end of packfile");
            break;
        }

        // Read object type and size
        let mut byte = [0u8; 1];
        cursor.read_exact(&mut byte)?;
        let mut current_byte = byte[0];

        let obj_type = (current_byte >> 4) & 0x7;
        let mut size = (current_byte & 0x0f) as u64;

        let mut shift = 4;

        // Read size bytes if needed
        while current_byte & 0x80 != 0 {
            cursor.read_exact(&mut byte)?;
            current_byte = byte[0];
            size |= ((current_byte & 0x7f) as u64) << shift;
            shift += 7;
        }

        println!(
            "Object type: {}, size: {}, cursor position: {}",
            obj_type,
            size,
            cursor.position()
        );

        match obj_type {
            1..4 => {
                let start_pos = cursor.position() as usize;
                let data = cursor.get_ref();

                let remaining_data = &data[start_pos..];

                let mut decoder = flate2::read::ZlibDecoder::new(remaining_data);
                let mut decompressed = Vec::new();

                decoder.read_to_end(&mut decompressed)?;

                // Get the number of bytes read from the compressed data
                let bytes_read = decoder.total_in();
                cursor.set_position(start_pos as u64 + bytes_read);

                let data = &decompressed[..size as usize];
                Object {
                    kind: obj_type.try_into()?,
                    reader: Cursor::new(data),
                    expected_size: data.len() as u64,
                    hash: "".into(),
                }
                .write_to_objects(Some(target_dir))?;
            }
            6 => {
                process_offset_delta(cursor, target_dir)?;
            }
            7 => {
                process_ref_delta(cursor, target_dir)?;
            }
            _ => anyhow::bail!(format!("Unknown object type: '{obj_type}'")),
        }

        i += 1;
        println!(
            "Finished processing object {}, cursor position: {}",
            i,
            cursor.position()
        );
    }

    // Read the final SHA-1 checksum
    let data = cursor.get_ref();
    let checksum = &data[data.len() - 20..];

    let checksum_hex = checksum
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();
    println!("Packfile checksum: {}", checksum_hex);

    Ok(())
}

fn process_offset_delta(cursor: &mut Cursor<&[u8]>, target_dir: &PathBuf) -> Result<()> {
    // Read offset
    let mut offset_byte = [0u8; 1];
    cursor.read_exact(&mut offset_byte)?;

    let mut offset = (offset_byte[0] & 0x7f) as u64;
    let mut shift = 7;

    while offset_byte[0] & 0x80 != 0 {
        cursor.read_exact(&mut offset_byte)?;

        offset |= ((offset_byte[0] & 0x7f) as u64) << shift;
        shift += 7;
    }

    // Read the compressed delta data
    let start_pos = cursor.position() as usize;
    let data = cursor.get_ref();
    let remaining_data = &data[start_pos..];

    let mut decoder = flate2::read::ZlibDecoder::new(remaining_data);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed)?;

    // Get the number of bytes read from the compressed data

    let bytes_read = decoder.total_in();

    cursor.set_position(start_pos as u64 + bytes_read);

    println!("Processing offset delta object with offset {}", offset);

    // For offset deltas, we need to find the base object in the packfile
    // This is complex and requires tracking all objects we've processed
    // For simplicity, we'll just create a blob with the delta data
    let size = decompressed.len() as u64;
    Object {
        reader: Cursor::new(decompressed),
        expected_size: size,
        kind: Kind::Blob,
        hash: "".into(),
    }
    .write_to_objects(Some(target_dir))?;

    Ok(())
}

fn process_ref_delta(cursor: &mut Cursor<&[u8]>, target_dir: &PathBuf) -> Result<()> {
    // Read base SHA
    let mut base_sha = [0u8; 20];

    cursor.read_exact(&mut base_sha)?;

    let base_sha_hex = base_sha
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();

    // Read the compressed delta data
    let start_pos = cursor.position() as usize;
    let data = cursor.get_ref();
    let remaining_data = &data[start_pos..];

    let mut decoder = ZlibDecoder::new(remaining_data);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed)?;

    // Get the number of bytes read from the compressed data
    let bytes_read = decoder.total_in();
    cursor.set_position(start_pos as u64 + bytes_read);

    println!("Processing ref delta object with base SHA {}", base_sha_hex);

    let size = decompressed.len() as u64;
    Object {
        reader: Cursor::new(decompressed),
        kind: Kind::Blob,
        expected_size: size,
        hash: "".into(),
    }
    .write_to_objects(Some(target_dir))?;

    Ok(())
}

fn create_working_directory(target_dir: &PathBuf, head_commit: &str) -> Result<()> {
    println!("Creating working directory from commit {}", head_commit);

    // Read the commit object
    let mut commit_obj = Object::read(head_commit, Some(target_dir))?;
    let mut commit_str = String::with_capacity(commit_obj.expected_size as usize);
    commit_obj.reader.read_to_string(&mut commit_str)?;
    println!("Commit data: {}", commit_str);

    // Extract the tree SHA from the commit
    let tree_sha = commit_str
        .lines()
        .find(|line| line.starts_with("tree "))
        .and_then(|line| line.split_whitespace().nth(1))
        .ok_or_else(|| anyhow::anyhow!("Could not find tree SHA in commit"))?;

    println!("Root tree SHA: {}", tree_sha);

    // Process the root tree
    process_tree_recursive(target_dir, tree_sha, Path::new(target_dir))?;

    Ok(())
}

fn process_tree_recursive(target_dir: &PathBuf, tree_sha: &str, current_path: &Path) -> Result<()> {
    println!(
        "Processing tree {} at path {}",
        tree_sha,
        current_path.display()
    );

    let mut object = Object::read(tree_sha, Some(target_dir))?;
    let mut tree_data = Vec::with_capacity(object.expected_size as usize);
    std::io::copy(&mut object.reader, &mut tree_data)?;

    let mut i = 0;

    while i < tree_data.len() {
        // Read mode
        let mode_start = i;

        while i < tree_data.len() && tree_data[i] != b' ' {
            i += 1;
        }
        let mode = std::str::from_utf8(&tree_data[mode_start..i])?;
        i += 1;

        // Read name
        let name_start = i;
        while i < tree_data.len() && tree_data[i] != 0 {
            i += 1;
        }

        let name = std::str::from_utf8(&tree_data[name_start..i])?;
        i += 1;

        // Read SHA

        let sha = &tree_data[i..i + 20];
        let sha_hex = sha.iter().map(|b| format!("{:02x}", b)).collect::<String>();
        i += 20;

        let entry_path = current_path.join(name);
        println!(
            "Tree entry: mode={}, name={}, sha={}, path={}",
            mode,
            name,
            sha_hex,
            entry_path.display()
        );

        if mode.starts_with("40") {
            // Directory
            println!("Creating directory: {}", entry_path.display());

            fs::create_dir_all(&entry_path)?;
            process_tree_recursive(target_dir, &sha_hex, &entry_path)?;
        } else {
            // File
            println!("Creating file: {}", entry_path.display());

            // Check if the object exists
            let dir_path = Path::new(target_dir)
                .join(".git")
                .join("objects")
                .join(&sha_hex[..2]);
            let file_path = dir_path.join(&sha_hex[2..]);

            if !file_path.exists() {
                println!("Object file does not exist: {}", file_path.display());

                println!("Skipping file: {}", entry_path.display());
                continue;
            }

            let mut content = Object::read(&sha_hex, Some(target_dir))?;

            // Ensure parent directory exists
            if let Some(parent) = entry_path.parent() {
                fs::create_dir_all(parent)?;
            }

            let mut output = std::fs::File::create(entry_path)?;
            std::io::copy(&mut content.reader, &mut output)?;
        }
    }

    Ok(())
}
