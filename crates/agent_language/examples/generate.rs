//! Writes generated (and mutated) programs as JSONL, one `{"id", "src"}` per
//! line, for the differential harness (`harness/differential.ts`).
//!
//! `cargo run -q -p agent_language --example generate -- --count 1000 > generated.jsonl`

use std::io::{BufWriter, Write};
use std::path::PathBuf;

use agent_language::KindTable;
use agent_language::generate::{Config, Layout, Vocabulary, mutate, program, sdk_program};
use arbitrary::Unstructured;
use clap::{Parser, ValueEnum};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Kind {
    /// Programs inside the language.
    Generated,
    /// Generated programs changed by one mutation.
    Mutated,
    /// Both, alternating.
    Both,
    /// Programs calling the members of `--table` (kind-tracked).
    Sdk,
}

#[derive(Parser, Debug)]
struct Args {
    /// How many programs of each kind.
    #[arg(long, default_value_t = 1000)]
    count: u32,
    /// Seed for the input bytes; the same seed writes the same programs.
    #[arg(long, default_value_t = 1)]
    seed: u64,
    /// Which programs to write.
    #[arg(long, value_enum, default_value_t = Kind::Generated)]
    kind: Kind,
    /// Most input bytes per program (sizes vary from 16 up to this).
    #[arg(long, default_value_t = 8192)]
    max_bytes: usize,
    /// Draw member and type names from this kind table.
    #[arg(long)]
    table: Option<PathBuf>,
}

/// Deterministic input bytes for program `index` (xorshift64*).
fn input(seed: u64, index: u32, max_bytes: usize) -> Vec<u8> {
    let mut state = (seed ^ u64::from(index).wrapping_mul(0x9e37_79b9_7f4a_7c15)) | 1;
    let mut next = move || {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        state.wrapping_mul(0x2545_f491_4f6c_dd1d)
    };
    let span = u64::try_from(max_bytes.saturating_sub(16).max(1)).unwrap_or(u64::MAX);
    let len = 16 + usize::try_from(next() % span).unwrap_or(0);
    (0..len).map(|_| next().to_le_bytes()[3]).collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let mut config = Config::default();

    let table = match &args.table {
        Some(path) => Some(KindTable::from_json(&std::fs::read_to_string(path)?)?),
        None => None,
    };

    if let Some(table) = &table {
        config.vocabulary = Vocabulary::from_table(table);
    }

    if args.kind == Kind::Sdk && table.is_none() {
        return Err("--kind sdk needs --table".into());
    }

    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());

    for index in 0..args.count {
        let bytes = input(args.seed, index, args.max_bytes);
        let mut u = Unstructured::new(&bytes);

        if let (Kind::Sdk, Some(table)) = (args.kind, &table) {
            let src = sdk_program(&mut u, table);
            let id = format!("sdk-{}-{index}", args.seed);
            writeln!(out, "{}", serde_json::json!({ "id": id, "src": src }))?;
            continue;
        }

        let generated = program(&mut u, &config);

        if args.kind != Kind::Mutated {
            let src = match index % 3 {
                0 => generated.render(Layout::Compact),
                1 => generated.render(Layout::Pretty),
                _ => generated.render_random(&mut u),
            };
            let id = format!("generated-{}-{index}", args.seed);
            writeln!(out, "{}", serde_json::json!({ "id": id, "src": src }))?;
        }

        if args.kind != Kind::Generated {
            let (src, mutation) = mutate(&generated, &mut u);
            let label = format!("{mutation:?}");
            let label: String = label
                .split(['(', ' '])
                .next()
                .unwrap_or("mutation")
                .to_string();
            let id = format!("mutated-{}-{index}-{label}", args.seed);
            writeln!(out, "{}", serde_json::json!({ "id": id, "src": src }))?;
        }
    }

    out.flush()?;
    Ok(())
}
