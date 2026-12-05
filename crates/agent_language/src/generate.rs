//! Generated programs for property tests and fuzzing (feature `generate`).
//!
//! [`program`] writes the source text of a random program inside the language
//! of `docs/design/agent-language.md` section 2: the G5 `main` shape, every
//! production reachable, statements ended by `;` (G1), no line break at a G2
//! spot, no `<`…`>` pair that G4 refuses, names that resolve and never collide
//! (S1–S5), ASCII only. It is written from the grammar, not from the parser,
//! so the two can disagree. Every choice comes from an
//! [`arbitrary::Unstructured`], so the same generator serves proptest (over a
//! byte vector) and cargo-fuzz (structure-aware). When the bytes run out every
//! choice takes its first, smallest option, so generation always ends.
//!
//! [`mutate`] changes a generated program by one step (a token deleted,
//! swapped or duplicated, a banned construct inserted, a `;` dropped, a line
//! break at a G2 spot, a non-ASCII character, ...); the result may or may not
//! be in the language. [`table`] writes a random kind table in the format of
//! section 5.1. [`sdk_program`] writes programs that call a table's members,
//! tracking kinds so that most are accepted by the analyzer.

mod expression;
mod generator;
mod literal;
mod mutate;
mod sdk;
mod statement;
mod table;
mod token;

use arbitrary::{Arbitrary, Unstructured};

pub use mutate::{Mutation, mutate};
pub use sdk::sdk_program;
pub use table::table;
pub use token::{Layout, Token, TokenKind};

use crate::KindTable;

/// Names the generator uses for properties and type annotations, so that
/// programs reach a kind table's members.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vocabulary {
    /// Member names (written after `.`).
    pub members: Vec<String>,
    /// Type names (written in annotations).
    pub types: Vec<String>,
}

impl Vocabulary {
    /// Every member and type name of a kind table, hidden members included.
    pub fn from_table(table: &KindTable) -> Vocabulary {
        let receivers = &table.data().receivers;
        let mut members: Vec<String> = receivers
            .values()
            .flat_map(|entry| entry.members.keys().cloned())
            .collect();
        members.sort();
        members.dedup();

        let mut types: Vec<String> = receivers
            .values()
            .filter_map(|entry| entry.class.clone())
            .collect();
        types.push("Macro".to_string());
        types.sort();
        types.dedup();

        Vocabulary { members, types }
    }
}

/// Limits on a generated program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// How deeply expressions and statements nest.
    pub max_depth: u8,
    /// Roughly how many tokens a program has at most.
    pub max_tokens: u32,
    /// Names for members and types besides the built-in ones.
    pub vocabulary: Vocabulary,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            max_depth: 8,
            max_tokens: 3000,
            vocabulary: Vocabulary::default(),
        }
    }
}

/// A generated program, as tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    tokens: Vec<Token>,
}

impl Program {
    /// The program's tokens.
    pub fn tokens(&self) -> &[Token] {
        &self.tokens
    }

    /// The source text with a fixed layout.
    pub fn render(&self, layout: Layout) -> String {
        token::render(&self.tokens, layout)
    }

    /// The source text with spacing, line breaks and comments chosen by `u`
    /// (line breaks only where G2 allows them). Every rendering of one program
    /// reads as the same tree.
    pub fn render_random(&self, u: &mut Unstructured<'_>) -> String {
        token::render_random(&self.tokens, u)
    }
}

/// Generates a program in the language.
pub fn program(u: &mut Unstructured<'_>, config: &Config) -> Program {
    let mut tokens = generator::Generator::new(u, config).module();
    token::enforce_angle_rule(&mut tokens);
    Program { tokens }
}

/// The source text of a generated program in a layout chosen by the input:
/// for `fuzz_target!(|program: GeneratedSource| …)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedSource(pub String);

impl<'a> Arbitrary<'a> for GeneratedSource {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<GeneratedSource> {
        let layout = u8::arbitrary(u)?;
        let program = program(u, &Config::default());

        let src = match layout % 3 {
            0 => program.render(Layout::Compact),
            1 => program.render(Layout::Pretty),
            _ => program.render_random(u),
        };

        Ok(GeneratedSource(src))
    }
}

/// A generated program changed by one mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MutatedSource {
    /// The mutated source text.
    pub src: String,
    /// What was changed.
    pub mutation: Mutation,
}

impl<'a> Arbitrary<'a> for MutatedSource {
    fn arbitrary(u: &mut Unstructured<'a>) -> arbitrary::Result<MutatedSource> {
        let program = program(u, &Config::default());
        let (src, mutation) = mutate(&program, u);
        Ok(MutatedSource { src, mutation })
    }
}

#[cfg(test)]
mod test;
