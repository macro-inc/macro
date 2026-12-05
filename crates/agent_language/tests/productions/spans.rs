//! A refusal's span covers exactly the text it is about (the API exposes
//! byte offsets; renderings show at least one caret, so they cannot tell a
//! one-character span from an empty one).

use agent_language::ast::ModuleItem;
use agent_language::parse;

use super::{accept, program};

/// The code and the source text under the first diagnostic of `src`.
fn refused_text(src: &str) -> (&'static str, String) {
    let diagnostics = parse(src).expect_err(src);
    let first = &diagnostics[0];
    (
        first.code.as_str(),
        src[first.span.start..first.span.end].to_string(),
    )
}

#[test]
fn refusals_cover_their_token() {
    let cases: &[(&str, &str, &str)] = &[
        ("n = a, b;", "E-COMMA", ","),
        ("n = -a ** 2;", "E-PAREN", "-a **"),
        ("delete xs[0];", "E-DELETE", "delete"),
        ("void a;", "E-VOID", "void"),
        ("yield a;", "E-GENERATOR", "yield"),
        ("n = ~a;", "E-BITWISE", "~"),
        ("n = <number>a;", "E-TYPEARGS", "<"),
        ("n = a.at`x`;", "E-TAGGED", "a.at`"),
        ("n = s.#x;", "E-CLASS", "#"),
        ("n = @a;", "E-DECORATOR", "@"),
        ("n = #a;", "E-CLASS", "#"),
        ("const t = [1,, 2];", "E-SYNTAX", ","),
        ("const o = { *m() {} };", "E-METHOD", "*"),
        ("const o = { a = 1 };", "E-SYNTAX", "="),
        ("n = 1; /* open", "E-SYNTAX", "/*"),
        ("n = 1_;", "E-SYNTAX", "_"),
        ("n = a \\u0061;", "E-CHAR", "\\"),
        ("const t = 'open;", "E-SYNTAX", "'open;"),
        ("const t = `open", "E-SYNTAX", "`"),
        ("const r = /open\n/;", "E-REGEX", "/"),
        ("const { ...{ k } } = { k: 1 };", "E-SYNTAX", "{"),
        ("const { [s]: v } = { k: 1 };", "E-SYNTAX", "["),
        ("const f = ({ k } = { k: 1 }) => k;", "E-SYNTAX", "="),
        ("@dec n = 1;", "E-DECORATOR", "@"),
        ("for (;;) {}", "E-SYNTAX", ";"),
        ("throw\nnew Error('x');", "E-LINEBREAK", "throw"),
        ("try {} catch ({ message }) {}", "E-SYNTAX", "{"),
        ("let t: | Task;", "E-SYNTAX", "|"),
        ("let t: Task & Channel;", "E-SYNTAX", "&"),
        ("let t: Task['id'];", "E-SYNTAX", "['"),
        ("let t: Sdk.Task;", "E-SYNTAX", "Sdk."),
        ("let t: keyof Task;", "E-SYNTAX", "keyof"),
        ("let t: { [key: string]: number };", "E-SYNTAX", "["),
        ("let t: [...Task[]];", "E-SYNTAX", "..."),
        ("n = xs.\n  length;", "E-LINEBREAK", ".\n  "),
        ("n = a?.(1);", "E-OPTCALL", "?.("),
        ("n = a /* < */ < b > (c) ? 1 : 0;", "E-ANGLE", "< b >"),
        (
            "n = a // <\n < b /* > */ > (c) ? 1 : 0;",
            "E-ANGLE",
            "< b /* > */ >",
        ),
    ];
    for (body, code, text) in cases {
        let src = program(body);
        assert_eq!(refused_text(&src), (*code, text.to_string()), "{body}");
    }

    let src = "function id<T>(x: T) { return x; }\nexport async function main({ macro }: CodeContext) {}\n";
    assert_eq!(refused_text(src), ("E-TYPEARGS", "<".to_string()));
}

#[test]
fn the_depth_refusal_covers_one_character() {
    let deep = program(&format!("n = {}1{};", "[".repeat(300), "]".repeat(300)));
    let (code, text) = refused_text(&deep);
    assert_eq!((code, text.len()), ("E-DEPTH", 1));
    let chain = program(&format!("n = xs{};", ".length".repeat(300)));
    let (code, text) = refused_text(&chain);
    assert_eq!((code, text.len()), ("E-DEPTH", 1));
    let arrays = program(&format!("let t: T{};", "[]".repeat(300)));
    assert_eq!(refused_text(&arrays).0, "E-DEPTH");
}

#[test]
fn the_export_keyword_span() {
    let module = accept("export async function main({ macro }: CodeContext) {}\n");
    let Some(ModuleItem::Export { export, .. }) = module.items.first() else {
        panic!("no export");
    };
    assert_eq!((export.start, export.end), (0, 6));
}
