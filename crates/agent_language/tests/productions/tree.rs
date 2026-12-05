//! The TREE_FORMAT printer (`ts_tree`).

use agent_language::ts_tree::print_module;

use super::accept;

#[test]
fn prints_the_format_example() {
    let module =
        accept("export async function main({ macro }: CodeContext) { return { data: 1 }; }");
    assert_eq!(
        print_module(&module),
        "(SourceFile (FunctionDeclaration (ExportKeyword) (AsyncKeyword) (Identifier main) (Parameter (ObjectBindingPattern (BindingElement (Identifier macro)))) (Block (ReturnStatement (ObjectLiteralExpression (PropertyAssignment (Identifier data) (NumericLiteral 3ff0000000000000)))))))"
    );
}

#[test]
fn prints_every_node_kind() {
    let module = accept(concat!(
        "const LIMIT: number = 2;\n",
        "function helper(x: number, y = 1, { k }: { k: number }, [first]: number[], z = undefined!) { return x; }\n",
        "export async function main({ macro }: CodeContext): Promise<unknown> {\n",
        "  let a = macro?.tasks.byId('x')!;\n",
        "  const xs = [1, ...[2]];\n",
        "  const o = { a, b: 1, 'c': 2, 3: 3, [`d`]: 4, ...{} };\n",
        "  const { a: renamed, 'q': q = 1, ...rest } = o;\n",
        "  const [, second = 2, ...others] = xs;\n",
        "  for await (const [i, x] of xs.entries()) { if (!x) continue; else break; }\n",
        "  for (let i = 0; i < 3; i++) { a = i as any; }\n",
        "  while (false) ;\n",
        "  try { throw new Error('x'); } catch (e) { } finally { }\n",
        "  try { } catch { }\n",
        "  const t = `a${1}b${2}c` + `plain`;\n",
        "  const r = /a+\\//g;\n",
        "  const f = async (p?: string, q = 1) => p ?? q;\n",
        "  const g = (x: number) => { return x; };\n",
        "  const v = typeof a === 'y' ? -(2 ** 2) : (a as any) instanceof Error;\n",
        "  let w = 0; w += 1; w -= 1; w *= 1; w /= 1; w %= 1; w **= 1; w ||= 1; w &&= 1; w ??= 1; --w; w--;\n",
        "  const z = xs?.[0] || null && true || false, m = new Map<string, number>();\n",
        "  const cmp = 1 == 2 || 1 != 2 || 1 !== 2 || 1 <= 2 || 1 >= 2 || 1 > 2 || 1 < 2 || +1 || 1 - 1 * 1 / 1 % 1;\n",
        "  return { data: [helper(1), LIMIT, await f(), g(1), v, z, cmp, t, r, second, others, rest, renamed, q, m] };\n",
        "}\n",
    ));
    insta::assert_snapshot!(print_module(&module).replace(" (", "\n("));
}

#[test]
fn prints_cooked_strings_as_json() {
    let module = accept(
        "const v = ['\\uD800', 'a\"b\\\\c', '\\n\\t\\u0001', '\\u{1F600}', '\\u2028', `\\r`];\nexport async function main({ macro }: CodeContext) {}\n",
    );
    let printed = print_module(&module);
    assert!(printed.contains(r#"(StringLiteral "\ud800")"#), "{printed}");
    assert!(
        printed.contains(r#"(StringLiteral "a\"b\\c")"#),
        "{printed}"
    );
    assert!(
        printed.contains(r#"(StringLiteral "\n\t\u0001")"#),
        "{printed}"
    );
    assert!(
        printed.contains("(StringLiteral \"\u{1F600}\")"),
        "{printed}"
    );
    assert!(
        printed.contains("(StringLiteral \"\u{2028}\")"),
        "{printed}"
    );
    assert!(
        printed.contains(r#"(NoSubstitutionTemplateLiteral "\r")"#),
        "{printed}"
    );
}
