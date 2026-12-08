use crate::Result;
use std::{fs, path::Path};

fn copy_tree(source: &Path, target: &Path) -> Result<()> {
    if !fs::symlink_metadata(source)?.is_dir() {
        return Err(format!("fixture is not a real directory: {}", source.display()).into());
    }
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(
            name.to_str(),
            Some(
                "node_modules"
                    | "bin"
                    | "obj"
                    | "dist"
                    | "build"
                    | ".svelte-kit"
                    | ".git"
                    | ".policy-reports"
                    | "test-results"
            )
        ) {
            continue;
        }
        let kind = entry.file_type()?;
        let destination = target.join(name);
        if kind.is_dir() {
            copy_tree(&entry.path(), &destination)?;
        } else if kind.is_file() {
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(destination)?;
            std::io::copy(&mut fs::File::open(entry.path())?, &mut output)?;
        } else {
            return Err(format!(
                "fixture contains a symlink or special file: {}",
                entry.path().display()
            )
            .into());
        }
    }
    Ok(())
}

/// Copies a consumer fixture into a fresh directory outside the source tree.
pub fn stage_fixture(source: &Path, target: &Path) -> Result<()> {
    let source_root = source.canonicalize()?;
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let destination_parent = parent.canonicalize()?;
    if destination_parent.starts_with(source_root) {
        return Err("acceptance output must be outside the example source tree".into());
    }
    if destination_parent != std::path::absolute(parent)? {
        return Err("acceptance output must have a canonical parent directory".into());
    }
    if !fs::symlink_metadata(source)?.is_dir() {
        return Err(format!("fixture is not a real directory: {}", source.display()).into());
    }
    fs::create_dir(target)?;
    copy_tree(source, target)
}
