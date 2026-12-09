//! Parsers for the text mj reads: `/proc`, cgroup v2, kache's config and
//! kache's event log.

use std::path::Path;

use nom::IResult;
use nom::Parser;
use nom::branch::alt;
use nom::bytes::complete::{tag, take_till1, take_until, take_while1};
use nom::character::complete::{char, digit1, line_ending, not_line_ending, space0, space1, u64};
use nom::combinator::{all_consuming, opt, rest};
use nom::multi::{many0, separated_list0};
use nom::sequence::{delimited, preceded, separated_pair, terminated};
use serde::Deserialize;

use crate::core::report::CacheCounts;

fn word(input: &str) -> IResult<&str, &str> {
    take_while1(|character: char| {
        character.is_ascii_alphanumeric() || character == '_' || character == '.'
    })(input)
}

/// `key value` lines, as in cgroup `cpu.stat` and `memory.events`.
pub fn space_separated_values(text: &str) -> Vec<(&str, u64)> {
    let line = terminated(separated_pair(word, space1, u64), opt(line_ending));
    many0(line)
        .parse(text)
        .map(|(_, pairs)| pairs)
        .unwrap_or_default()
}

/// `key: value [kB]` lines, as in `/proc/meminfo` and `/proc/<pid>/io`.
/// Values with a `kB` unit are returned in bytes.
pub fn colon_separated_values(text: &str) -> Vec<(&str, u64)> {
    let line = terminated(
        (
            word,
            char(':'),
            space0,
            u64,
            opt(preceded(space1, tag("kB"))),
        ),
        opt(line_ending),
    )
    .map(|(key, _, _, value, unit)| {
        let multiplier = if unit.is_some() { 1024 } else { 1 };
        (key, value.saturating_mul(multiplier))
    });
    many0(line)
        .parse(text)
        .map(|(_, pairs)| pairs)
        .unwrap_or_default()
}

pub fn value_of(pairs: &[(&str, u64)], key: &str) -> Option<u64> {
    pairs
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

/// A line's leading word and its `k=v` fields.
type FieldsLine<'a> = (&'a str, Vec<(&'a str, &'a str)>);

/// `k=v` fields after a leading word, e.g. a pressure or `io.stat` line.
fn fields_line(input: &str) -> IResult<&str, FieldsLine<'_>> {
    let field = separated_pair(
        word,
        char('='),
        take_till1(|character: char| character.is_whitespace()),
    );
    terminated(
        (
            take_till1(|character: char| character.is_whitespace()),
            preceded(space0, separated_list0(space1, field)),
        ),
        (space0, opt(line_ending)),
    )
    .parse(input)
}

/// Sums `rbytes` and `wbytes` over every device line of a cgroup `io.stat`.
pub fn io_stat_bytes(text: &str) -> (u64, u64) {
    let Ok((_, lines)) = many0(fields_line).parse(text) else {
        return (0, 0);
    };

    let mut read = 0u64;
    let mut written = 0u64;
    for (_, fields) in lines {
        for (key, value) in fields {
            let Ok(bytes) = value.parse::<u64>() else {
                continue;
            };
            match key {
                "rbytes" => read = read.saturating_add(bytes),
                "wbytes" => written = written.saturating_add(bytes),
                _ => {}
            }
        }
    }
    (read, written)
}

/// The `some` line's `total=` (microseconds of stall) of a pressure file,
/// cgroup (`cpu.pressure`) or system-wide (`/proc/pressure/cpu`).
pub fn pressure_some_total_us(text: &str) -> Option<u64> {
    let (_, lines) = many0(fields_line).parse(text).ok()?;
    let (_, fields) = lines.into_iter().find(|(kind, _)| *kind == "some")?;
    let (_, total) = fields.into_iter().find(|(key, _)| *key == "total")?;
    total.parse().ok()
}

/// The cgroup v2 path of a process from `/proc/<pid>/cgroup` (`0::/path`).
pub fn unified_cgroup_path(text: &str) -> Option<&str> {
    let line = (
        tag::<&str, &str, nom::error::Error<&str>>("0::"),
        not_line_ending,
    );
    let mut lines = many0(alt((
        terminated(line.map(|(_, path)| Some(path)), opt(line_ending)),
        terminated(
            take_till1(|character: char| character == '\n'),
            opt(line_ending),
        )
        .map(|_| None),
    )));
    let (_, paths) = lines.parse(text).ok()?;
    paths.into_iter().flatten().next()
}

/// The parent pid from `/proc/<pid>/stat`. The command name in parentheses
/// may itself contain `) `, so parse after the last `)`.
pub fn parent_pid_from_stat(text: &str) -> Option<u32> {
    let after_name = &text[text.rfind(')')? + 1..];
    let mut parser = (
        space1::<&str, nom::error::Error<&str>>,
        word,
        space1,
        digit1,
    );
    let (_, (_, _state, _, parent)) = parser.parse(after_name).ok()?;
    parent.parse().ok()
}

/// A `mod` declaration of a justfile: the module's name and its explicit
/// path, if any (`mod rust 'tooling/just/rust.just'`, `mod? web`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JustModule<'a> {
    pub name: &'a str,
    pub path: Option<&'a str>,
}

/// The declarations of a justfile that name recipes: its modules, the files
/// it imports and its aliases (`alias clippy := rust::clippy`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JustDeclarations<'a> {
    pub modules: Vec<JustModule<'a>>,
    pub imports: Vec<&'a str>,
    pub aliases: Vec<(&'a str, &'a str)>,
}

enum JustDeclaration<'a> {
    Module(JustModule<'a>),
    Import(&'a str),
    Alias(&'a str, &'a str),
}

/// The `mod`, `import` and `alias` declarations of a justfile, in order.
/// Declarations start a line; anything else is skipped.
pub fn just_declarations(text: &str) -> JustDeclarations<'_> {
    fn name(input: &str) -> IResult<&str, &str> {
        take_while1(|character: char| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })(input)
    }
    fn quoted(input: &str) -> IResult<&str, &str> {
        alt((
            delimited(char('\''), take_until("'"), char('\'')),
            delimited(char('"'), take_until("\""), char('"')),
        ))
        .parse(input)
    }
    let module = (
        tag("mod"),
        opt(char('?')),
        space1,
        name,
        opt(preceded(space1, quoted)),
    )
        .map(|(_, _, _, name, path)| JustDeclaration::Module(JustModule { name, path }));
    let import = (tag("import"), opt(char('?')), space1, quoted)
        .map(|(_, _, _, path)| JustDeclaration::Import(path));
    let target = take_while1(|character: char| {
        character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | ':')
    });
    let alias = (
        tag("alias"),
        space1,
        name,
        space0,
        tag(":="),
        space0,
        target,
    )
        .map(|(_, _, name, _, _, _, target)| JustDeclaration::Alias(name, target));
    let mut declaration = all_consuming(terminated(
        alt((module, import, alias)),
        (space0, opt(preceded(char('#'), rest))),
    ));

    let mut declarations = JustDeclarations::default();
    for line in text.lines() {
        match declaration.parse(line) {
            Ok((_, JustDeclaration::Module(module))) => declarations.modules.push(module),
            Ok((_, JustDeclaration::Import(path))) => declarations.imports.push(path),
            Ok((_, JustDeclaration::Alias(name, target))) => {
                declarations.aliases.push((name, target));
            }
            Err(_) => {}
        }
    }
    declarations
}

/// The `local_store = "<path>"` setting of kache's `config.toml`.
pub fn kache_local_store(text: &str) -> Option<&str> {
    let setting = (
        space0::<&str, nom::error::Error<&str>>,
        tag("local_store"),
        space0,
        char('='),
        space0,
        char('"'),
        take_until("\""),
        char('"'),
        rest,
    )
        .map(|(_, _, _, _, _, _, path, _, _)| path);
    let mut setting = all_consuming(setting);
    text.lines()
        .find_map(|line| setting.parse(line).ok().map(|(_, path)| path))
}

#[derive(Deserialize)]
struct KacheEvent {
    root: Option<String>,
    result: Option<String>,
}

/// Counts the kache compile events in `lines` (its `events.jsonl`) whose
/// workspace root is inside `worktree`; other worktrees build at the same
/// time on a shared machine.
pub fn kache_counts(lines: &str, worktree: &Path) -> CacheCounts {
    let mut counts = CacheCounts::default();

    for line in lines.lines() {
        let Ok(event) = serde_json::from_str::<KacheEvent>(line) else {
            continue;
        };
        let (Some(root), Some(result)) = (event.root, event.result) else {
            continue;
        };
        if !Path::new(&root).starts_with(worktree) {
            continue;
        }

        match result.as_str() {
            "miss" => counts.misses += 1,
            "error" => counts.errors += 1,
            result if result.ends_with("hit") => counts.hits += 1,
            _ => counts.uncached += 1,
        }
    }
    counts
}

#[cfg(test)]
mod test;
