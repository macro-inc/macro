use super::*;

/// The offset of the `)` that closes the `(` at offset 0 of `src`.
fn close(src: &str) -> Option<usize> {
    let mut scan = Scan {
        bytes: src.as_bytes(),
        matches: Vec::new(),
    };
    scan.run(0)
}

/// The offset of the last `)` in `src`: where a correct scan ends.
fn last_paren(src: &str) -> Option<usize> {
    src.rfind(')')
}

/// Asserts the scan from offset 0 ends at the last `)` of `src`.
fn closes_at_end(src: &str) {
    assert_eq!(close(src), last_paren(src), "{src:?}");
}

#[test]
fn plain_and_nested_parentheses() {
    closes_at_end("(a)");
    closes_at_end("(a, (b), [c], {d: (e)})");
    assert_eq!(close("(a) (b)"), Some(2));

    // Every inner match is recorded on the way.
    let src = "((a)(b(c)))";
    let mut scan = Scan {
        bytes: src.as_bytes(),
        matches: Vec::new(),
    };
    assert_eq!(scan.run(0), Some(10));
    let mut matches = scan.matches.clone();
    matches.sort_unstable();
    assert_eq!(matches, vec![(0, 10), (1, 3), (4, 9), (6, 8)]);
}

#[test]
fn white_space_and_comments() {
    closes_at_end("(a / 2 / (1))");
    closes_at_end("(a\t/\n2\r/ (1))");
    closes_at_end("(a /* ) */ )");
    closes_at_end("(a /* ) * / */)");
    closes_at_end("(a // )\n)");
    closes_at_end("(a // )\r)");
    closes_at_end("(a // )\u{2028})");
    closes_at_end("(a // )\u{2029})");
    closes_at_end("(a // \u{2027})\n)".replace('\u{2027}', "x").as_str());
    assert_eq!(close("(a /* never closed )"), None);
    assert_eq!(close("(a // )"), None);
}

#[test]
fn strings() {
    closes_at_end("('(')");
    closes_at_end("(\")\")");
    closes_at_end("('\\')')");
    closes_at_end("('\\\\', ')')");
    closes_at_end("('a\\\r\nb)')");
    closes_at_end("('a\\\nb)')");
    closes_at_end("(\"it's)\")");
    assert_eq!(close("('a\nb')"), None);
    assert_eq!(close("('a\rb')"), None);
    assert_eq!(close("('open"), None);
}

#[test]
fn templates() {
    closes_at_end("(`)`)");
    closes_at_end("(`${ ')' }`)");
    closes_at_end("(`a${b}c${ (d) }e)`)");
    closes_at_end("(`${ `${')'}` }`)");
    closes_at_end("(`\\`)`)");
    closes_at_end("(`$x)`)");
    closes_at_end("(`$`, `${`$`}`)");
    closes_at_end("(`${ { k: ')' }.k }`)");
    assert_eq!(close("(`open"), None);
    assert_eq!(close("(`${ a"), None);
}

#[test]
fn regular_expressions_and_division() {
    // After an operator or at the start a `/` begins a regular expression.
    closes_at_end("(/)/)");
    closes_at_end("(/[)/]/)");
    closes_at_end("(/\\//)");
    closes_at_end("(/\\))/g)");
    closes_at_end("(x = /)/gi)");
    closes_at_end("(f(/)/))");
    closes_at_end("(x => /)/)");
    closes_at_end("([.../)/])");
    closes_at_end("(typeof /)/)");
    closes_at_end("(a, /)/)");
    // After an operand it divides.
    closes_at_end("(a / b / (c))");
    closes_at_end("(a.b / 2 / (c))");
    closes_at_end("(a.delete / 2 / (c))");
    closes_at_end("(a?.return / 2 / (c))");
    closes_at_end("(a[0] / 2 / (c))");
    closes_at_end("(f(a) / 2 / (c))");
    closes_at_end("('s' / 2 / (c))");
    closes_at_end("(`t` / 2 / (c))");
    closes_at_end("(/r/ / 2 / (c))");
    closes_at_end("({} / 2 / (c))");
    closes_at_end("(7. / 2 / (c))");
    closes_at_end("(7.5 / 2 / (c))");
    closes_at_end("(1e3 / 2 / (c))");
    closes_at_end("(1e+3 / 2 / (c))");
    closes_at_end("(1E-3 / 2 / (c))");
    closes_at_end("(0x1E / 2 / (c))");
    closes_at_end("(0b1 / 2 / (c))");
    closes_at_end("(.5 / 2 / (c))");
    closes_at_end("(1_0 / 2 / (c))");
    closes_at_end("(a++ / 2 / (c))");
    closes_at_end("(b! / 2 / (c))");
    closes_at_end("(b.x! / 2 / (c))");
    closes_at_end("(b?.x! / 2 / (c))");
    closes_at_end("((b)! / 2 / (c))");
    closes_at_end("(b.x()! / 2 / (c))");
    closes_at_end("(b!! / 2 / (c))");
    closes_at_end("(!/)/.test(s))");
    closes_at_end("(a !== /)/)");
    closes_at_end("(a-- / 2 / (c))");
    closes_at_end("([...a] / 2 / (c))");
    closes_at_end("(o.if (a) / 2 / (c))");
    // `++` before an operand keeps the regular-expression reading.
    closes_at_end("(++/)/.lastIndex)");
    // `/=` after an operand is division-assignment.
    closes_at_end("(a /= 2 / (c))");
    assert_eq!(close("(/a\n/)"), None);
    assert_eq!(close("(/a\u{2028}/)"), None);
    assert_eq!(close("(/a\\\n/)"), None);
    assert_eq!(close("(/open"), None);
}

#[test]
fn statements_inside_arrow_bodies() {
    // A statement may start with a regular expression.
    closes_at_end("(() => { if (a) /)/.test(s); })");
    closes_at_end("(() => { while (a) /)/.test(s); })");
    closes_at_end("(() => { for (const x of y) /)/.test(s); })");
    closes_at_end("(async () => { for await (const x of y) /)/.test(s); })");
    closes_at_end("(() => { a; /)/.test(s); })");
    closes_at_end("(() => { { } /)/.test(s); })");
    closes_at_end("(() => { if (a) {} else /)/.test(s); })");
    closes_at_end("(() => { if (a) {} else { } /)/.test(s); })");
    closes_at_end("(() => { try { } finally { } /)/.test(s); })");
    closes_at_end("(() => { return /)/; })");
    closes_at_end("(function f(a) { } /)/)");
    // An object literal's `}` ends an operand.
    closes_at_end("(x = { k: 1 } / 2 / (c))");
}

#[test]
fn mismatched_brackets_end_the_scan() {
    assert_eq!(close("([)]"), None);
    assert_eq!(close("({)}"), None);
    assert_eq!(close("(})"), None);
    assert_eq!(close("(])"), None);
    assert_eq!(close("(`${)}`)"), None);
    assert_eq!(close("(a"), None);
}

#[test]
fn what_follows_the_closing_parenthesis() {
    let after = |src: &str| Parser::new(src).after_matching_paren(0);
    assert_eq!(after("(a) => a"), AfterParen::Arrow);
    assert_eq!(after("(a)=>a"), AfterParen::Arrow);
    assert_eq!(after("(a) /* ) */ => a"), AfterParen::Arrow);
    assert_eq!(after("(a) // c\n => a"), AfterParen::Arrow);
    assert_eq!(after("(a)\u{2028}=> a"), AfterParen::Arrow);
    assert_eq!(after("(a): T => a"), AfterParen::Colon { after_close: 3 });
    assert_eq!(after("((b)) : T"), AfterParen::Colon { after_close: 5 });
    assert_eq!(after("(a) = b"), AfterParen::Other);
    assert_eq!(after("(a) + b"), AfterParen::Other);
    assert_eq!(after("(a"), AfterParen::Other);
    assert_eq!(after("(a) /* never closed => a"), AfterParen::Other);

    // Inner matches found by one scan are used by the next query.
    let parser = Parser::new("((a) => a)");
    assert_eq!(parser.after_matching_paren(0), AfterParen::Other);
    assert_eq!(
        parser.paren_matches.borrow().get(&1).copied(),
        Some(Some(3))
    );
    assert_eq!(parser.after_matching_paren(1), AfterParen::Arrow);
    assert_eq!(parser.after_matching_paren(0), AfterParen::Other);
}

/// A wrong regex-or-division choice inside the inner parentheses swallows
/// the inner `)`, so the outer `(` is left without its match.
#[test]
fn a_misread_slash_would_unbalance_the_parentheses() {
    for operand in [
        "a++", "a--", "b!", "b.x!", "7.", ".5", "1e+3", "_a", "$", "a.typeof", "[...a]", "'s'",
        "`t`", "/r/g", "(a)", "x[0]", "{}.k",
    ] {
        closes_at_end(&format!("(({operand} / 2) / 3)"));
    }
    // A regex after `await (…)` that is not a `for await` head stays division.
    closes_at_end("((await (a) / 2) / 3)");
    // `...` is a spread: a keyword after it keeps its meaning.
    closes_at_end("([...typeof /)/])");
    // A lone `=` or `+` is not `=>` or `++`.
    closes_at_end("(a=/)/)");
    closes_at_end("(a +/)/.test(s))");
    // After `;` a `{` opens a block, whose `}` lets a statement start.
    closes_at_end("(() => { a; { } /)/.test(s); })");
    // An escape late in a string or a regular expression.
    closes_at_end("(x, 'ab\\')')");
    closes_at_end("((/a\\/)/) / (b))");
    // A function body's `{` may follow comments after its `)`.
    closes_at_end("(function f(a) /* c */ { } /)/)");
    closes_at_end("(function f(a) // c\n { } /)/)");
    closes_at_end("(a /*/ ) */)");
    closes_at_end("(a /**/ / 2 / (c))");
    // A three-byte character that is not a line terminator.
    closes_at_end("(a // \u{2026} )\n)");
}

#[test]
fn a_comment_right_before_the_arrow() {
    let after = |src: &str| Parser::new(src).after_matching_paren(0);
    assert_eq!(after("(a) /* c */=> a"), AfterParen::Arrow);
    assert_eq!(after("(a)/**/=> a"), AfterParen::Arrow);
}
