//! Embed the starter agent recursively, including files added later, minus
//! what only exists in the monorepo checkout (installs, scratch scripts, the
//! workspace Biome config); and every brain migration's manifest and program
//! from `packages/teammate/.migrations` (never its `test/` cases).

use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn main() -> io::Result<()> {
    let manifest = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR")
            .ok_or_else(|| io::Error::other("Cargo did not set CARGO_MANIFEST_DIR"))?,
    );
    let output = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| io::Error::other("Cargo did not set OUT_DIR"))?,
    );
    let root = manifest.join("../../packages/starter-agent");
    let mut files = Vec::new();
    collect(&root, &root, &mut files)?;
    files.sort();

    let mut source = String::from("&[\n");
    for (relative, absolute, executable) in files {
        source.push_str(&format!(
            "TemplateFile {{ path: {relative:?}, contents: include_str!({absolute:?}), executable: {executable} }},\n"
        ));
    }
    source.push_str("]\n");
    fs::write(output.join("workspace_template.rs"), source)?;

    let migrations = manifest.join("../../packages/teammate/.migrations");
    fs::write(
        output.join("brain_migrations.rs"),
        brain_migrations(&migrations)?,
    )?;
    Ok(())
}

/// Files in `.migrations` beside the numbered folders.
const MIGRATION_NOTES: [&str; 2] = ["README.md", ".gitkeep"];

/// `&[EmbeddedMigration { .. }, ..]` for every `<NN>/` with its
/// `MIGRATION.md` and `main.ts`; anything else there fails the build.
fn brain_migrations(root: &Path) -> io::Result<String> {
    println!("cargo:rerun-if-changed={}", root.display());
    let mut folders = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if MIGRATION_NOTES.contains(&name.as_str()) {
            continue;
        }
        if !entry.file_type()?.is_dir()
            || name.is_empty()
            || !name.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(io::Error::other(format!(
                "packages/teammate/.migrations/{name}: only numbered migration folders belong here"
            )));
        }
        folders.push(name);
    }
    folders.sort();
    let mut source = String::from("&[\n");
    for folder in folders {
        let directory = root.join(&folder);
        println!("cargo:rerun-if-changed={}", directory.display());
        let file = |name: &str| -> io::Result<String> {
            let path = directory.join(name);
            println!("cargo:rerun-if-changed={}", path.display());
            if !path.is_file() {
                return Err(io::Error::other(format!(
                    "packages/teammate/.migrations/{folder} needs {name}"
                )));
            }
            path.to_str()
                .map(str::to_owned)
                .ok_or_else(|| io::Error::other("non-UTF-8 migration path"))
        };
        source.push_str(&format!(
            "EmbeddedMigration {{ folder: {folder:?}, manifest: include_str!({:?}), program: include_str!({:?}) }},\n",
            file("MIGRATION.md")?,
            file("main.ts")?,
        ));
    }
    source.push_str("]\n");
    Ok(source)
}

fn collect(
    root: &Path,
    directory: &Path,
    files: &mut Vec<(String, String, bool)>,
) -> io::Result<()> {
    // Watching directories as well as files detects additions and removals.
    println!("cargo:rerun-if-changed={}", directory.display());
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if skipped(&entry.file_name().to_string_lossy()) {
            continue;
        }
        // `CLAUDE.md` is a symlink to `AGENTS.md`; the repo gets its contents.
        let metadata = fs::metadata(&path)?;
        let kind = metadata.file_type();
        if kind.is_dir() {
            collect(root, &path, files)?;
        } else if kind.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(io::Error::other)?
                .to_str()
                .ok_or_else(|| io::Error::other("non-UTF-8 template path"))?;
            let absolute = path
                .to_str()
                .ok_or_else(|| io::Error::other("non-UTF-8 template path"))?;
            files.push((
                relative.replace('\\', "/"),
                absolute.to_owned(),
                metadata.permissions().mode() & 0o111 != 0,
            ));
        } else {
            return Err(io::Error::other(format!(
                "template entry must be a regular file: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Entries of the monorepo checkout that are not part of an agent's repo.
fn skipped(name: &str) -> bool {
    matches!(
        name,
        "node_modules" | ".worktrees" | ".direnv" | "biome.jsonc"
    ) || name.starts_with(".scripts")
        || name.ends_with(".tsbuildinfo")
}
