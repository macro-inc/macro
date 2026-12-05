//! SDK-calling programs drawn from a kind table, for the analyzer and the
//! oracles: chains from the context objects, selectors, variables holding SDK
//! objects, lists of them through `for…of`, `map` and `Promise.all`, streams
//! through `for await`, unions through annotated variables and helpers,
//! branches on data the runtime oracle randomizes, and module calls. Kinds are
//! tracked with the table so most programs are accepted by `analyze`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use arbitrary::Unstructured;

use crate::table::{Member, TableView};
use crate::{Kind, KindTable, Receiver};

const CONTEXT: [&str; 3] = ["macro", "session", "execution"];

/// Data arguments for SDK and module calls.
const DATA_ARGUMENTS: [&str; 8] = [
    "'x'",
    "1",
    "{ name: 'n' }",
    "[1, 2]",
    "{ maxItems: 3 }",
    "true",
    "null",
    "{ title: 'a', body: 'b' }",
];

/// A binding the program holds, with its kind.
#[derive(Clone, Debug)]
struct Var {
    name: String,
    kind: Kind,
}

/// How a member is reached on every receiver of a set.
enum Access {
    Call(Kind),
    Prop(Kind),
}

struct Sdk<'g, 'u> {
    u: &'g mut Unstructured<'u>,
    table: &'g KindTable,
    view: TableView<'g>,
    vars: Vec<Var>,
    helpers: Vec<String>,
    next: u32,
    depth: usize,
    lines: usize,
    /// Inside a helper, where `module` is not in scope (only `main` has it).
    in_helper: bool,
}

/// Generates an SDK-calling program over `table`.
pub fn sdk_program(u: &mut Unstructured<'_>, table: &KindTable) -> String {
    let mut sdk = Sdk {
        u,
        table,
        view: TableView::new(table),
        vars: Vec::new(),
        helpers: Vec::new(),
        next: 0,
        depth: 1,
        lines: 0,
        in_helper: false,
    };

    for name in CONTEXT {
        if let Some(kind) = sdk.view.context(name) {
            sdk.vars.push(Var {
                name: name.to_string(),
                kind,
            });
        }
    }

    let mut body = String::new();
    let count = 1 + sdk.pick(10);

    for _ in 0..count {
        sdk.step(&mut body);
    }

    let result = sdk.result();
    sdk.line(&mut body, &format!("return {{ data: {result} }};"));

    let mut out = String::from("// Generated from a kind table.\n");
    out.push_str(
        "export async function main({ macro, session, execution, module }: CodeContext) {\n",
    );
    out.push_str(&body);
    out.push_str("}\n");

    for helper in sdk.helpers {
        out.push_str(&helper);
    }

    out
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == '$');
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

impl Sdk<'_, '_> {
    fn byte(&mut self) -> u8 {
        self.u.arbitrary::<u8>().unwrap_or(0)
    }

    fn pick(&mut self, n: usize) -> usize {
        if n <= 1 {
            return 0;
        }

        usize::from(self.byte()) % n
    }

    fn chance(&mut self, p: u8) -> bool {
        self.byte() > 255 - p
    }

    fn fresh(&mut self, stem: &str) -> String {
        let name = format!("{stem}{}", self.next);
        self.next += 1;
        name
    }

    fn line(&mut self, out: &mut String, text: &str) {
        let _ = writeln!(out, "{}{text}", "  ".repeat(self.depth));
        self.lines += 1;
    }

    fn room(&self) -> bool {
        !self.u.is_empty() && self.lines < 200 && self.depth < 5
    }

    // ---- kinds ----

    fn receivers(kind: &Kind) -> Option<&BTreeSet<Receiver>> {
        match kind {
            Kind::Obj(set) => Some(set),
            _ => None,
        }
    }

    /// `lookup` over every receiver of a set (K-SDKPROP, K-SDKCALL): any
    /// hidden member, a call on one receiver and a property on another, or a
    /// missing join gives nothing.
    fn access(&mut self, receivers: &BTreeSet<Receiver>, member: &str) -> Option<Access> {
        let mut call: Option<Kind> = None;
        let mut prop: Option<Kind> = None;

        for receiver in receivers {
            match self.view.lookup(receiver, member) {
                Member::Hidden => return None,
                Member::Absent => {}
                Member::Call(entry) => {
                    call = Some(match call {
                        Some(kind) => kind.join(&entry.returns)?,
                        None => entry.returns.clone(),
                    });
                }
                Member::Prop(entry) => {
                    prop = Some(match prop {
                        Some(kind) => kind.join(&entry.kind)?,
                        None => entry.kind.clone(),
                    });
                }
            }
        }

        match (call, prop) {
            (Some(kind), None) => Some(Access::Call(kind)),
            (None, Some(kind)) => Some(Access::Prop(kind)),
            _ => None,
        }
    }

    /// A usable member of a receiver set, with how it is reached.
    fn member(&mut self, receivers: &BTreeSet<Receiver>) -> Option<(String, Access)> {
        let mut names: Vec<String> = receivers
            .iter()
            .filter_map(|receiver| self.table.receiver(receiver))
            .flat_map(|entry| entry.members.keys().cloned())
            .filter(|name| is_identifier(name))
            .collect();
        names.sort();
        names.dedup();

        for _ in 0..4 {
            let index = self.pick(names.len());
            let name = names.get(index)?.clone();

            if let Some(access) = self.access(receivers, &name) {
                return Some((name, access));
            }
        }

        None
    }

    fn vars_where(&self, filter: impl Fn(&Kind) -> bool) -> Vec<Var> {
        self.vars
            .iter()
            .filter(|var| filter(&var.kind))
            .cloned()
            .collect()
    }

    fn pick_var(&mut self, filter: impl Fn(&Kind) -> bool) -> Option<Var> {
        let choices = self.vars_where(filter);
        let index = self.pick(choices.len());
        choices.get(index).cloned()
    }

    /// A class receiver usable as a type annotation naming exactly itself.
    fn type_name(&mut self, receivers: &BTreeSet<Receiver>) -> Option<String> {
        let mut iter = receivers.iter();
        let only = iter.next()?;

        if iter.next().is_some() || !is_identifier(only) {
            return None;
        }

        let exact = Kind::obj([only.clone()])?;
        (self.view.type_kind(only) == Some(exact)).then(|| only.to_string())
    }

    // ---- expressions ----

    fn arguments(&mut self) -> String {
        let count = self.pick(3);
        let mut parts = Vec::new();

        for _ in 0..count {
            let part = match self.pick(4) {
                0 => self.pick_var(Kind::is_data_like).map(|var| var.name),
                1 => self
                    .pick_var(|kind| matches!(kind, Kind::Obj(_) | Kind::Opaque))
                    .map(|var| var.name),
                _ => None,
            };
            let part = part.unwrap_or_else(|| {
                let index = self.pick(DATA_ARGUMENTS.len());
                DATA_ARGUMENTS
                    .get(index)
                    .copied()
                    .unwrap_or("1")
                    .to_string()
            });
            parts.push(part);
        }

        parts.join(", ")
    }

    /// A data expression for a test.
    fn condition(&mut self) -> String {
        match self.pick_var(Kind::is_data_like) {
            Some(var) => match self.pick(4) {
                0 => var.name,
                1 => format!("String({}).length > 2", var.name),
                2 => format!("Array.isArray({})", var.name),
                _ => format!("{} === null", var.name),
            },
            None => "Math.random() < 0.5".to_string(),
        }
    }

    /// `start.m(args).n…`: up to three member steps from an object.
    fn chain(&mut self, start: &Var) -> Option<(String, Kind)> {
        let mut expression = start.name.clone();
        let mut kind = start.kind.clone();
        let mut steps = 0;

        loop {
            let receivers = Self::receivers(&kind)?.clone();
            let (name, access) = self.member(&receivers)?;

            kind = match access {
                Access::Call(returns) => {
                    let arguments = self.arguments();
                    let _ = write!(expression, ".{name}({arguments})");
                    returns
                }
                Access::Prop(prop) => {
                    let _ = write!(expression, ".{name}");
                    prop
                }
            };
            steps += 1;

            if steps >= 3 || !self.chance(110) {
                return Some((expression, kind));
            }

            // Continue through a promise of an object with `(await …)`.
            if let Kind::Promise(inner) = &kind
                && matches!(inner.as_ref(), Kind::Obj(_))
            {
                expression = format!("(await {expression})");
                kind = inner.as_ref().clone();
            } else if !matches!(kind, Kind::Obj(_)) {
                return Some((expression, kind));
            }
        }
    }

    // ---- statements ----

    fn step(&mut self, out: &mut String) {
        if !self.room() {
            return;
        }

        let has_list = !self
            .vars_where(|kind| matches!(kind, Kind::List(_)))
            .is_empty();
        let has_shape = !self
            .vars_where(|kind| matches!(kind, Kind::Record(_) | Kind::Tuple(_)))
            .is_empty();
        let weights: [u8; 7] = [
            8,
            if has_list { 4 } else { 0 },
            if has_shape { 2 } else { 0 },
            if self.depth < 4 { 2 } else { 0 },
            2,
            if self.depth == 1 && !self.in_helper && self.helpers.len() < 2 {
                1
            } else {
                0
            },
            if self.in_helper { 0 } else { 1 },
        ];
        let total: usize = weights.iter().map(|w| usize::from(*w)).sum();
        let mut roll = self.pick(total);
        let mut choice = 0;

        for (index, weight) in weights.iter().enumerate() {
            if roll < usize::from(*weight) {
                choice = index;
                break;
            }

            roll -= usize::from(*weight);
        }

        match choice {
            1 => self.list_step(out),
            2 => self.shape_step(out),
            3 => self.branch(out),
            4 => self.union_step(out),
            5 => self.helper_step(out),
            6 => self.module_step(out),
            _ => self.sdk_step(out),
        }
    }

    /// Binds a value of `kind` written as `expression`, awaiting a promise and
    /// iterating a stream.
    fn bind(&mut self, out: &mut String, expression: &str, kind: Kind) {
        match kind {
            Kind::Promise(inner) => {
                let name = self.fresh("v");
                self.line(out, &format!("const {name} = await {expression};"));
                self.vars.push(Var {
                    name,
                    kind: inner.as_ref().awaited(),
                });
            }
            Kind::Stream(inner) => {
                let name = self.fresh("item");
                self.line(out, &format!("for await (const {name} of {expression}) {{"));
                self.block(
                    out,
                    vec![Var {
                        name,
                        kind: inner.as_ref().clone(),
                    }],
                    true,
                );
                self.line(out, "}");
            }
            kind => {
                let name = self.fresh("v");
                self.line(out, &format!("const {name} = {expression};"));
                self.vars.push(Var { name, kind });
            }
        }
    }

    /// A nested block with `bindings` in scope; its own bindings end with it.
    fn block(&mut self, out: &mut String, bindings: Vec<Var>, in_loop: bool) {
        let saved = self.vars.len();
        self.vars.extend(bindings);
        self.depth += 1;
        let count = 1 + self.pick(3);

        for _ in 0..count {
            self.step(out);
        }

        if in_loop && self.chance(60) {
            let condition = self.condition();
            self.line(out, &format!("if ({condition}) break;"));
        }

        self.depth -= 1;
        self.vars.truncate(saved);
    }

    fn sdk_step(&mut self, out: &mut String) {
        let Some(start) = self.pick_var(|kind| matches!(kind, Kind::Obj(_))) else {
            return;
        };

        if let Some((expression, kind)) = self.chain(&start) {
            self.bind(out, &expression, kind);
        }
    }

    /// `for…of`, `map`, `Promise.all(… .map(…))`, `[0]`, `filter(Boolean)`.
    fn list_step(&mut self, out: &mut String) {
        let Some(list) = self.pick_var(|kind| matches!(kind, Kind::List(_))) else {
            return;
        };
        let Kind::List(element) = &list.kind else {
            return;
        };
        let element = element.as_ref().clone();
        let name = list.name.clone();

        match self.pick(5) {
            0 => {
                let item = self.fresh("x");
                self.line(out, &format!("for (const {item} of {name}) {{"));
                self.block(
                    out,
                    vec![Var {
                        name: item,
                        kind: element,
                    }],
                    true,
                );
                self.line(out, "}");
            }
            1 => {
                let value = self.fresh("v");
                self.line(out, &format!("const {value} = {name}[0];"));
                self.vars.push(Var {
                    name: value,
                    kind: element,
                });
            }
            2 => {
                let value = self.fresh("v");
                self.line(out, &format!("const {value} = {name}.filter(Boolean);"));
                self.vars.push(Var {
                    name: value,
                    kind: list.kind.clone(),
                });
            }
            _ => {
                let Some(receivers) = Self::receivers(&element).cloned() else {
                    return;
                };
                let Some((member, access)) = self.member(&receivers) else {
                    return;
                };
                let item = self.fresh("x");

                match access {
                    Access::Call(Kind::Promise(inner)) => {
                        let arguments = self.arguments();
                        let value = self.fresh("v");
                        self.line(
                            out,
                            &format!(
                                "const {value} = await Promise.all({name}.map(({item}) => {item}.{member}({arguments})));"
                            ),
                        );
                        let kind = Kind::list(inner.as_ref().awaited());
                        self.vars.push(Var { name: value, kind });
                    }
                    Access::Prop(kind) if !matches!(kind, Kind::Promise(_) | Kind::Stream(_)) => {
                        let value = self.fresh("v");
                        self.line(
                            out,
                            &format!("const {value} = {name}.map(({item}) => {item}.{member});"),
                        );
                        self.vars.push(Var {
                            name: value,
                            kind: Kind::list(kind),
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    fn shape_step(&mut self, out: &mut String) {
        let Some(var) = self.pick_var(|kind| matches!(kind, Kind::Record(_) | Kind::Tuple(_)))
        else {
            return;
        };
        let value = self.fresh("v");

        match &var.kind {
            Kind::Record(fields) => {
                let names: Vec<(String, Kind)> = fields
                    .iter()
                    .filter(|(name, _)| is_identifier(name))
                    .map(|(name, kind)| (name.clone(), kind.clone()))
                    .collect();
                let index = self.pick(names.len());

                if let Some((field, kind)) = names.get(index).cloned() {
                    self.bind(out, &format!("{}.{field}", var.name), kind);
                }
            }
            Kind::Tuple(positions) => {
                let index = self.pick(positions.len());

                if let Some(kind) = positions.get(index).cloned() {
                    self.line(out, &format!("const {value} = {}[{index}];", var.name));
                    self.vars.push(Var { name: value, kind });
                }
            }
            _ => {}
        }
    }

    fn branch(&mut self, out: &mut String) {
        let condition = self.condition();
        self.line(out, &format!("if ({condition}) {{"));
        self.block(out, Vec::new(), false);

        if self.chance(100) {
            self.line(out, "} else {");
            self.block(out, Vec::new(), false);
        }

        self.line(out, "}");
    }

    /// `const u: A | B = test ? a : b;`: a value of either class.
    fn union_step(&mut self, out: &mut String) {
        let typed: Vec<(Var, String)> = self
            .vars_where(|kind| matches!(kind, Kind::Obj(_)))
            .into_iter()
            .filter_map(|var| {
                let receivers = Self::receivers(&var.kind)?;
                let name = self.type_name(receivers)?;
                Some((var, name))
            })
            .collect();
        let first = self.pick(typed.len());
        let second = self.pick(typed.len());
        let (Some((left, left_type)), Some((right, right_type))) =
            (typed.get(first).cloned(), typed.get(second).cloned())
        else {
            return;
        };

        if left_type == right_type {
            return;
        }

        let Some(kind) = left.kind.join(&right.kind) else {
            return;
        };
        let condition = self.condition();
        let name = self.fresh("either");
        self.line(
            out,
            &format!(
                "const {name}: {left_type} | {right_type} = {condition} ? {} : {};",
                left.name, right.name
            ),
        );
        self.vars.push(Var { name, kind });
    }

    /// `const r = await helper(task, 1);` with `async function helper(p: Task, n: number)`.
    fn helper_step(&mut self, out: &mut String) {
        let typed: Vec<(Var, String)> = self
            .vars_where(|kind| matches!(kind, Kind::Obj(_)))
            .into_iter()
            .filter_map(|var| {
                let receivers = Self::receivers(&var.kind)?;
                let name = self.type_name(receivers)?;
                Some((var, name))
            })
            .collect();
        let index = self.pick(typed.len());
        let Some((argument, type_name)) = typed.get(index).cloned() else {
            return;
        };

        let helper = self.fresh("helper");
        let parameter = self.fresh("p");
        let saved_vars = std::mem::replace(
            &mut self.vars,
            vec![
                Var {
                    name: parameter.clone(),
                    kind: argument.kind.clone(),
                },
                Var {
                    name: "n".to_string(),
                    kind: Kind::Num,
                },
            ],
        );
        let saved_depth = std::mem::replace(&mut self.depth, 1);
        self.in_helper = true;
        let mut body = String::new();
        let count = 1 + self.pick(3);

        for _ in 0..count {
            self.step(&mut body);
        }

        let result = self
            .pick_var(Kind::is_data_like)
            .map_or_else(|| "null".to_string(), |var| var.name);
        self.line(&mut body, &format!("return {result};"));
        self.depth = saved_depth;
        self.vars = saved_vars;
        self.in_helper = false;

        self.helpers.push(format!(
            "\nasync function {helper}({parameter}: {type_name}, n: number) {{\n{body}}}\n"
        ));

        let value = self.fresh("v");
        self.line(
            out,
            &format!("const {value} = await {helper}({}, 1);", argument.name),
        );
        self.vars.push(Var {
            name: value,
            kind: Kind::Data,
        });
    }

    fn module_step(&mut self, out: &mut String) {
        let names = ["render", "summarize", "parse"];
        let index = self.pick(names.len());
        let function = names.get(index).copied().unwrap_or("render");
        let argument = self.pick_var(Kind::is_data_like).map_or_else(
            || "{ text: 'x' }".to_string(),
            |var| format!("{{ value: {} }}", var.name),
        );
        let value = self.fresh("v");
        self.line(
            out,
            &format!("const {value} = await module.{function}({argument});"),
        );
        self.vars.push(Var {
            name: value,
            kind: Kind::Data,
        });
    }

    /// `{ a: d1, b: d2 }` from data bindings, or `null`.
    fn result(&mut self) -> String {
        let data = self.vars_where(Kind::is_data_like);

        if data.is_empty() {
            return "null".to_string();
        }

        let fields: Vec<String> = data
            .iter()
            .take(4)
            .enumerate()
            .map(|(index, var)| format!("f{index}: {}", var.name))
            .collect();
        format!("{{ {} }}", fields.join(", "))
    }
}
