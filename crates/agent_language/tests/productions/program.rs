//! 2.2 Program: the module, its items, the export and G5 (main's shape).

use super::{accept, reject_programs};

/// `main` with `params` as its parameter list and an empty body.
fn main_with(params: &str) -> String {
    format!("export async function main({params}) {{\n  return {{ data: 1 }};\n}}\n")
}

#[test]
fn modules_and_items() {
    // production: module
    // production: module_item
    accept("export async function main({ macro }: CodeContext) {}");
    accept(
        "// What it does.\nconst LIMIT = 5;\nlet count = 0;\nfunction helper(x: number) { return x + LIMIT; }\nasync function load(id: string) { return id; }\nexport async function main({ macro, session, execution, module }: CodeContext) {\n  return { data: helper(count) };\n}\nconst AFTER = 1;\n",
    );
    insta::assert_snapshot!(reject_programs(&[
        "",
        "console.log(1);\nexport async function main({ macro }: CodeContext) {}\n",
        "if (true) {}\nexport async function main({ macro }: CodeContext) {}\n",
        "async(1);\nexport async function main({ macro }: CodeContext) {}\n",
        "import Handlebars from 'handlebars';\nexport async function main({ macro }: CodeContext) {}\n",
        "import type { Task } from '@macro-inc/sdk';\nexport async function main({ macro }: CodeContext) {}\n",
        "type Item = { id: string };\nexport async function main({ macro }: CodeContext) {}\n",
        "interface Item { id: string }\nexport async function main({ macro }: CodeContext) {}\n",
        "enum Color { Red }\nexport async function main({ macro }: CodeContext) {}\n",
        "declare const x: number;\nexport async function main({ macro }: CodeContext) {}\n",
        "namespace N {}\nexport async function main({ macro }: CodeContext) {}\n",
        "class A {}\nexport async function main({ macro }: CodeContext) {}\n",
        "var x = 1;\nexport async function main({ macro }: CodeContext) {}\n",
        "@decorate\nexport async function main({ macro }: CodeContext) {}\n",
        "export async function main({ macro }: CodeContext) {}\n}\n",
    ]));
}

#[test]
fn export_declaration() {
    // production: export_declaration
    accept(&main_with("{ macro }: CodeContext"));
    accept(
        "export async function main({ macro }: CodeContext): Promise<{ data: number }> {\n  return { data: 1 };\n}\n",
    );
    insta::assert_snapshot!(reject_programs(&[
        "export function main({ macro }: CodeContext) {}\n",
        "export default async function main({ macro }: CodeContext) {}\n",
        "export const main = async ({ macro }: CodeContext) => {};\n",
        "export { main };\nasync function main({ macro }: CodeContext) {}\n",
        "export async function* main({ macro }: CodeContext) {}\n",
        "export async\nfunction main({ macro }: CodeContext) {}\n",
        "export async function main({ macro }: CodeContext) {}\nexport async function other({ macro }: CodeContext) {}\n",
        "export async function run({ macro }: CodeContext) {}\n",
    ]));
}

#[test]
fn main_receives_only_the_context_names() {
    // G5; A12.
    accept(&main_with("{ macro }: CodeContext"));
    accept(&main_with("{ execution, module }: CodeContext"));
    accept(&main_with("{}: CodeContext"));
    accept(&main_with(
        "{ macro, session, execution, module, }: CodeContext",
    ));
    insta::assert_snapshot!(reject_programs(&[
        &main_with("{ macro, token }: CodeContext"),
        &main_with("{ session, token }: CodeContext"),
        &main_with("ctx: CodeContext"),
        &main_with(""),
        &main_with("{ macro }"),
        &main_with("{ macro }: Context"),
        &main_with("{ macro: m }: CodeContext"),
        &main_with("{ macro = null }: CodeContext"),
        &main_with("{ macro, macro }: CodeContext"),
        &main_with("{ macro, ...rest }: CodeContext"),
        &main_with("{ macro }: CodeContext, extra: number"),
        &main_with("[macro]: CodeContext"),
        "export async function main({ macro }: CodeContext) {\n  return { data: token };\n}\n",
    ]));
}
