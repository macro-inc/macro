//! The shared libraries a binary loads, found with `ldd` once at startup:
//! the sandbox's root has nothing else, so each is bound read-only at its
//! own path.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The loader's cache, bound too when the host has one, so the loader finds
/// libraries in the system directories as it does outside.
const LOADER_CACHE: &str = "/etc/ld.so.cache";

/// Every library (and loader) `binaries` load, plus the loader cache.
///
/// Each binary's own loader (its ELF interpreter) lists what it loads
/// (`ld.so --list`, what `ldd` does with the system's loader): a binary
/// built against another libc than the system's (a Nix closure in a Debian
/// image) resolves its libraries differently from the system's `ldd`.
pub async fn libraries(binaries: &[&Path]) -> Result<Vec<PathBuf>, rootcause::Report> {
    let mut found = BTreeSet::new();
    for binary in binaries {
        // A static binary loads nothing.
        let Some(loader) = interpreter(binary)? else {
            continue;
        };
        let output = tokio::process::Command::new(&loader)
            .arg("--list")
            .arg(binary)
            .env_clear()
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|error| rootcause::report!("cannot run {}: {error}", loader.display()))?;
        if !output.status.success() {
            return Err(rootcause::report!(
                "{} --list {} failed: {}",
                loader.display(),
                binary.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        found.insert(loader);
        found.extend(parse_ldd(&String::from_utf8_lossy(&output.stdout))?);
    }
    if Path::new(LOADER_CACHE).is_file() {
        found.insert(PathBuf::from(LOADER_CACHE));
    }
    Ok(found.into_iter().collect())
}

/// The ELF interpreter (`PT_INTERP`) of a 64-bit little-endian binary.
pub(crate) fn interpreter(binary: &Path) -> Result<Option<PathBuf>, rootcause::Report> {
    use std::os::unix::fs::FileExt;
    let unreadable =
        |error: std::io::Error| rootcause::report!("cannot read {}: {error}", binary.display());
    let not_elf = || rootcause::report!("{} is not a 64-bit little-endian ELF", binary.display());
    let file = std::fs::File::open(binary).map_err(unreadable)?;
    let read = |offset: u64, length: usize| -> Result<Vec<u8>, rootcause::Report> {
        let mut bytes = vec![0; length];
        file.read_exact_at(&mut bytes, offset).map_err(unreadable)?;
        Ok(bytes)
    };
    let header = read(0, 64)?;
    let table = program_headers(&header).ok_or_else(not_elf)?;
    let headers = read(table.offset, table.length)?;
    match interp_segment(&headers, table.entry_size).ok_or_else(not_elf)? {
        None => Ok(None),
        Some((offset, size)) => {
            let path = read(offset, size)?;
            let path = path.split(|byte| *byte == 0).next().unwrap_or_default();
            Ok(Some(PathBuf::from(
                std::str::from_utf8(path).map_err(|_| not_elf())?,
            )))
        }
    }
}

/// Where an ELF header says its program headers are.
pub(crate) struct ProgramHeaders {
    offset: u64,
    entry_size: usize,
    length: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// The program header table of a 64-bit little-endian ELF header.
pub(crate) fn program_headers(header: &[u8]) -> Option<ProgramHeaders> {
    // \x7fELF, ELFCLASS64, ELFDATA2LSB.
    if header.get(..6)? != b"\x7fELF\x02\x01" {
        return None;
    }
    let entry_size = usize::from(u16_at(header, 0x36)?);
    let entries = usize::from(u16_at(header, 0x38)?);
    Some(ProgramHeaders {
        offset: u64_at(header, 0x20)?,
        entry_size,
        length: entry_size.checked_mul(entries)?,
    })
}

/// `(offset, size)` of the `PT_INTERP` segment, `Some(None)` without one.
pub(crate) fn interp_segment(headers: &[u8], entry_size: usize) -> Option<Option<(u64, usize)>> {
    const PT_INTERP: u32 = 3;
    if entry_size < 56 {
        return None;
    }
    for header in headers.chunks_exact(entry_size) {
        if u32_at(header, 0)? == PT_INTERP {
            return Some(Some((
                u64_at(header, 8)?,
                usize::try_from(u64_at(header, 32)?).ok()?,
            )));
        }
    }
    Some(None)
}

/// The absolute paths in `ldd` output. `name => path (addr)` gives the path;
/// the loader's line (`interp => ldd's loader (addr)`, or `interp (addr)`)
/// gives both sides, since the binary uses its own interpreter, not ldd's.
pub(crate) fn parse_ldd(output: &str) -> Result<Vec<PathBuf>, rootcause::Report> {
    use nom::{
        Parser,
        branch::alt,
        bytes::complete::{tag, take_till1},
        character::complete::space0,
        combinator::{opt, rest},
        sequence::preceded,
    };
    let mut paths = Vec::new();
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let word = || take_till1::<_, _, nom::error::Error<&str>>(|c: char| c.is_whitespace());
        let parsed = (
            word(),
            opt(preceded(
                (space0, tag("=>"), space0),
                alt((tag("not found"), word())),
            )),
            rest,
        )
            .parse(line);
        let Ok((_, (name, target, _))) = parsed else {
            return Err(rootcause::report!("unreadable ldd line: {line}"));
        };
        if target == Some("not found") {
            return Err(rootcause::report!("ldd: {name} not found"));
        }
        for path in [Some(name), target].into_iter().flatten() {
            if path.starts_with('/') {
                paths.push(PathBuf::from(path));
            }
        }
    }
    Ok(paths)
}

#[cfg(test)]
mod test;
