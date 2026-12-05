//! 2.5 Types.

use agent_language::ast::{BindingTarget, LiteralType, ModuleItem, PredefinedType, TypeKind};

use super::{accept, accept_bodies, reject_bodies};

/// The annotation of `let v: <type>;` at the top level.
fn type_of(annotation: &str) -> TypeKind {
    let src = format!(
        "let v: {annotation};\nexport async function main({{ macro }}: CodeContext) {{}}\n"
    );
    let module = accept(&src);
    match module.items.first() {
        Some(ModuleItem::Lexical(declaration)) => {
            assert!(matches!(
                declaration.bindings[0].target,
                BindingTarget::Identifier(_)
            ));
            declaration.bindings[0]
                .type_annotation
                .clone()
                .unwrap()
                .kind
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn type_annotations() {
    // production: type_annotation
    // production: union_type
    // production: primary_type
    assert!(matches!(
        type_of("string"),
        TypeKind::Predefined(PredefinedType::String)
    ));
    assert!(matches!(type_of("Task | null"), TypeKind::Union(members) if members.len() == 2));
    assert!(
        matches!(type_of("Task[][]"), TypeKind::Array(inner) if matches!(inner.kind, TypeKind::Array(_)))
    );
    assert!(
        matches!(type_of("(Task | Document)[]"), TypeKind::Array(inner) if matches!(inner.kind, TypeKind::Paren(_)))
    );
    assert!(matches!(type_of("-1"), TypeKind::Literal(LiteralType::Number(n)) if n == -1.0));
    assert!(matches!(
        type_of("true"),
        TypeKind::Literal(LiteralType::Boolean(true))
    ));
    assert!(matches!(
        type_of("false"),
        TypeKind::Literal(LiteralType::Boolean(false))
    ));
    for (word, expected) in [
        ("any", PredefinedType::Any),
        ("unknown", PredefinedType::Unknown),
        ("number", PredefinedType::Number),
        ("boolean", PredefinedType::Boolean),
        ("string", PredefinedType::String),
        ("void", PredefinedType::Void),
        ("null", PredefinedType::Null),
        ("undefined", PredefinedType::Undefined),
        ("never", PredefinedType::Never),
        ("object", PredefinedType::Object),
    ] {
        assert_eq!(type_of(word), TypeKind::Predefined(expected), "{word}");
        assert_eq!(expected.as_str(), word);
    }
    accept_bodies(&[
        "let t: any; let u: unknown; let v: number; let w: boolean; let x: void; let y: undefined; let z: never; let o: object;",
        "let t: 'open' | 'done' | 3 | -1 | true | false;",
        "let t: Promise<Array<Task>>;",
        "let t: Map<string, number[]>;",
        "let t: AsyncIterable<Task>;",
        "let t: ReadonlyArray<Task>;",
        "let t: Record<string, unknown>;",
        "let t: Task\n  | Document;",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "let t: | Task;",
        "let t: Task & Document;",
        "let t: (x: number) => number;",
        "let t: () => void;",
        "let t: typeof a;",
        "let t: keyof Task;",
        "let t: readonly string[];",
        "let t: Sdk.Task;",
        "let t: Task['id'];",
        "let t: `a${string}`;",
        "let t: <T>(x: T) => T;",
        "let t: this;",
        "let t: ;",
        "let t: Task\n[];",
    ]));
}

#[test]
fn type_arguments() {
    // production: type_arguments
    accept_bodies(&[
        "let t: Promise<Task>;",
        "let t: Map<string, Task | null>;",
        "let t: Array<Array<number>>= [];",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "let t: Promise<>;",
        "let t: Promise<Task;",
        "let t: Map<string,>;"
    ]));
}

#[test]
fn object_types() {
    // production: object_type
    // production: property_signature
    accept_bodies(&[
        "let t: {};",
        "let t: { id: string };",
        "let t: { id: string; done?: boolean, 'due-date': number; 7: number; };",
        "let t: { nested: { deep: Task[] } };",
        "let t: { readonly: boolean; get: number };",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "let t: { [key: string]: number };",
        "let t: { m(): void };",
        "let t: { readonly id: string };",
        "let t: { get id: string };",
        "let t: { set 'id': string };",
        "let t: { id: string id2: string };",
        "let t: { constructor: string };",
        "let t: { id };",
    ]));
}

#[test]
fn tuple_types() {
    // production: tuple_type
    accept_bodies(&[
        "let t: [];",
        "let t: [Task, string];",
        "let t: [Task, [number, string],];",
    ]);
    insta::assert_snapshot!(reject_bodies(&[
        "let t: [Task?];",
        "let t: [...Task[]];",
        "let t: [Task string];"
    ]));
}
