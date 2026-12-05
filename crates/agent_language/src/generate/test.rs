use arbitrary::Unstructured;

use super::token::{Token, TokenKind, enforce_angle_rule};
use super::{Config, Layout, MutatedSource, program, table};

fn bytes(seed: u64, len: usize) -> Vec<u8> {
    // A small xorshift: deterministic input without a dependency.
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

#[test]
fn empty_input_gives_the_smallest_program() {
    let program = program(&mut Unstructured::new(&[]), &Config::default());
    assert_eq!(
        program.render(Layout::Compact),
        "export async function main({}:CodeContext){}\n"
    );
}

#[test]
fn programs_are_deterministic_ascii_with_one_main() {
    for seed in 0..200 {
        let input = bytes(seed, 4096);
        let first = program(&mut Unstructured::new(&input), &Config::default());
        let second = program(&mut Unstructured::new(&input), &Config::default());
        assert_eq!(first, second);

        let src = first.render(Layout::Pretty);
        assert!(src.is_ascii(), "{src}");
        assert!(!src.contains("<!--") && !src.contains("-->"), "{src}");
        assert_eq!(
            src.matches("export async function main(").count(),
            1,
            "{src}"
        );
    }
}

#[test]
fn a_greater_than_after_a_less_than_at_its_level_or_deeper_becomes_greater_equal() {
    let mut tokens = vec![
        Token::new("a", TokenKind::Word),
        Token::new("<", TokenKind::BinaryLess),
        Token::new("b", TokenKind::Word),
        Token::new(",", TokenKind::Punct),
        Token::new("(", TokenKind::Punct),
        Token::new("c", TokenKind::Word),
        Token::new(">", TokenKind::BinaryGreater),
        Token::new("d", TokenKind::Word),
        Token::new(")", TokenKind::Punct),
        Token::new(">", TokenKind::BinaryGreater),
        Token::new("e", TokenKind::Word),
        Token::new("&&", TokenKind::Punct),
        Token::new(">", TokenKind::BinaryGreater),
    ];
    enforce_angle_rule(&mut tokens);
    let texts: Vec<&str> = tokens.iter().map(|token| token.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "a", "<", "b", ",", "(", "c", ">=", "d", ")", ">=", "e", "&&", ">"
        ]
    );
}

#[test]
fn every_generated_table_loads() {
    for seed in 0..300 {
        let input = bytes(seed, 512);
        let text = table(&mut Unstructured::new(&input));
        let loaded = crate::KindTable::from_json(&text);
        assert!(loaded.is_ok(), "{:?}\n{text}", loaded.err());
    }
}

#[test]
fn mutations_run_on_any_input() {
    for seed in 0..300 {
        let input = bytes(seed, 2048);
        let mutated: MutatedSource =
            arbitrary::Arbitrary::arbitrary(&mut Unstructured::new(&input)).unwrap();
        assert!(!mutated.src.is_empty());
    }
}
