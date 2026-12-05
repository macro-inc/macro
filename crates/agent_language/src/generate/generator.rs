//! The generator's state: input choices, emitted tokens and scopes, and the
//! program production (section 2.2).

use std::collections::BTreeSet;

use arbitrary::Unstructured;

use super::Config;
use super::token::{Token, TokenKind};

/// The names `main`'s parameter may hold (G5).
pub(super) const CONTEXT_NAMES: [&str; 4] = ["macro", "session", "execution", "module"];

/// Stems of generated binding names; a counter keeps every name unique.
const NAME_STEMS: [&str; 16] = [
    "item", "task", "doc", "x", "n", "list", "acc", "row", "name", "total", "_tmp", "$v", "value",
    "ok", "i", "Data",
];

/// A name a scope declares.
#[derive(Clone, Debug)]
pub(super) struct Binding {
    pub(super) name: String,
    /// A `let` (S4: only these are assigned).
    pub(super) mutable: bool,
    /// A function declaration (callable by name, hoisted).
    pub(super) function: bool,
}

/// One block scope.
#[derive(Clone, Debug, Default)]
struct Scope {
    bindings: Vec<Binding>,
    /// Names referenced in this scope or any scope inside it, which a later
    /// declaration here must not shadow (S1: a use before the declaration).
    used: BTreeSet<String>,
}

/// The function a statement is in.
#[derive(Clone, Copy, Debug)]
struct FunctionContext {
    /// `await` and `for await` are allowed (S5).
    is_async: bool,
    /// `return` is allowed.
    in_function: bool,
    /// Enclosing loops in this function (`break`/`continue`).
    loops: u8,
}

/// Generates one program.
pub(super) struct Generator<'g, 'u> {
    u: &'g mut Unstructured<'u>,
    pub(super) config: &'g Config,
    tokens: Vec<Token>,
    scopes: Vec<Scope>,
    functions: Vec<FunctionContext>,
    /// Names being declared whose initializer or pattern is still being
    /// written: no reference may name them, inner or outer.
    hidden: Vec<String>,
    next_name: u32,
    pub(super) depth: u8,
    /// The next token may not follow a line break (G2).
    glue_next: bool,
    /// The next token starts a statement.
    pub(super) statement_next: bool,
    /// Tokens being pushed are inside a type.
    pub(super) in_type: bool,
    /// No arrow function in the expression being written (an `await`
    /// operand, whose parentheses the harness's older SWC emitter drops).
    pub(super) no_arrow: bool,
}

impl<'g, 'u> Generator<'g, 'u> {
    pub(super) fn new(u: &'g mut Unstructured<'u>, config: &'g Config) -> Self {
        Generator {
            u,
            config,
            tokens: Vec::new(),
            scopes: vec![Scope::default()],
            functions: vec![FunctionContext {
                is_async: false,
                in_function: false,
                loops: 0,
            }],
            hidden: Vec::new(),
            next_name: 0,
            depth: 0,
            glue_next: false,
            statement_next: false,
            in_type: false,
            no_arrow: false,
        }
    }

    // ---- choices ----

    /// A byte of input; 0 once the input is used up.
    pub(super) fn byte(&mut self) -> u8 {
        self.u.arbitrary::<u8>().unwrap_or(0)
    }

    /// A number below `n` (`n` at most 256); 0 once the input is used up, so
    /// option 0 of every choice must be the smallest.
    pub(super) fn pick(&mut self, n: usize) -> usize {
        if n <= 1 {
            return 0;
        }

        usize::from(self.byte()) % n
    }

    /// An index into `weights` with the given relative weights; 0 once the
    /// input is used up.
    pub(super) fn weighted(&mut self, weights: &[u8]) -> usize {
        let total: usize = weights.iter().map(|weight| usize::from(*weight)).sum();

        if total == 0 {
            return 0;
        }

        let mut roll = usize::from(self.byte()) % total;

        for (index, weight) in weights.iter().enumerate() {
            let weight = usize::from(*weight);

            if roll < weight {
                return index;
            }

            roll -= weight;
        }

        0
    }

    /// True with probability `p`/256; false once the input is used up.
    pub(super) fn chance(&mut self, p: u8) -> bool {
        self.byte() > 255 - p
    }

    /// No room left: only leaves from here on.
    pub(super) fn exhausted(&self) -> bool {
        self.u.is_empty()
            || self.tokens.len() >= usize::try_from(self.config.max_tokens).unwrap_or(usize::MAX)
            || self.depth >= self.config.max_depth
    }

    /// Another item in a list: less likely the deeper it is.
    pub(super) fn more(&mut self, count: usize, max: usize) -> bool {
        if count >= max || self.exhausted() {
            return false;
        }

        let p = 200u8.saturating_sub(self.depth.saturating_mul(18));
        self.chance(p)
    }

    // ---- tokens ----

    pub(super) fn push(&mut self, text: impl Into<String>, kind: TokenKind) {
        let mut token = Token::new(text, kind);
        token.break_before = !self.glue_next;
        token.statement_start = self.statement_next;
        token.in_type = self.in_type;
        self.glue_next = false;
        self.statement_next = false;
        self.tokens.push(token);
    }

    pub(super) fn punct(&mut self, text: &str) {
        self.push(text, TokenKind::Punct);
    }

    pub(super) fn word(&mut self, text: &str) {
        self.push(text, TokenKind::Word);
    }

    /// `.`, with the name after it on the same line: TypeScript reports
    /// "Identifier expected" for `a.` newline `b c` (it guesses the name is
    /// missing), so a line break never follows a dot.
    pub(super) fn dot(&mut self) {
        self.punct(".");
        self.glue();
    }

    /// The next token follows on the same line (G2).
    pub(super) fn glue(&mut self) {
        self.glue_next = true;
    }

    /// Marks the last token as a whole primary expression.
    pub(super) fn mark_primary(&mut self) {
        if let Some(token) = self.tokens.last_mut() {
            token.primary = true;
        }
    }

    pub(super) fn token_count(&self) -> usize {
        self.tokens.len()
    }

    pub(super) fn token_at(&self, index: usize) -> Option<&Token> {
        self.tokens.get(index)
    }

    /// Whether the expression from `start` begins with `{`, behind any
    /// number of `(`: such a statement or concise body needs its parentheses,
    /// which the harness's older SWC emitter drops.
    pub(super) fn starts_with_brace(&self, start: usize) -> bool {
        self.tokens
            .get(start..)
            .into_iter()
            .flatten()
            .find(|token| !(token.kind == TokenKind::Punct && token.text == "("))
            .is_some_and(|token| token.kind == TokenKind::Punct && token.text == "{")
    }

    /// Wraps the tokens from `start` in parentheses.
    pub(super) fn parenthesize_from(&mut self, start: usize) {
        let mut open = Token::new("(", TokenKind::Punct);

        if let Some(first) = self.tokens.get_mut(start) {
            open.break_before = first.break_before;
            open.statement_start = first.statement_start;
            first.statement_start = false;
            first.break_before = true;
        }

        if start <= self.tokens.len() {
            self.tokens.insert(start, open);
        }

        self.punct(")");
    }

    /// Wraps the tokens from `start` in `[` … `]`.
    pub(super) fn bracket_from(&mut self, start: usize) {
        self.parenthesize_from(start);

        if let Some(open) = self.tokens.get_mut(start) {
            open.text = "[".to_string();
        }

        if let Some(close) = self.tokens.last_mut() {
            close.text = "]".to_string();
        }
    }

    /// Turns the expression from `start` into `{ return <expression>; }`.
    pub(super) fn block_return_from(&mut self, start: usize) {
        if start > self.tokens.len() {
            return;
        }

        let mut open = Token::new("{", TokenKind::Punct);

        if let Some(first) = self.tokens.get(start) {
            open.break_before = first.break_before;
        }

        let mut keyword = Token::new("return", TokenKind::Word);
        keyword.statement_start = true;

        if let Some(first) = self.tokens.get_mut(start) {
            first.break_before = false;
        }

        self.tokens.insert(start, keyword);
        self.tokens.insert(start, open);
        self.punct(";");
        self.punct("}");
    }

    // ---- scopes ----

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }

    pub(super) fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub(super) fn declare(&mut self, name: &str, mutable: bool, function: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings.push(Binding {
                name: name.to_string(),
                mutable,
                function,
            });
        }
    }

    pub(super) fn declared_here(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.bindings.iter().any(|b| b.name == name))
    }

    pub(super) fn used_here(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.used.contains(name))
    }

    /// Every binding a reference here can name, innermost first, shadowed and
    /// hidden ones left out.
    pub(super) fn visible(&self) -> Vec<(usize, Binding)> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut out = Vec::new();

        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            for binding in scope.bindings.iter().rev() {
                if seen.insert(binding.name.as_str()) && !self.hidden.contains(&binding.name) {
                    out.push((depth, binding.clone()));
                }
            }
        }

        out
    }

    /// Records a reference to `name`, declared in scope `depth`, in every
    /// scope from here out to that one.
    pub(super) fn use_name(&mut self, name: &str, depth: usize) {
        for scope in self.scopes.iter_mut().skip(depth) {
            scope.used.insert(name.to_string());
        }
    }

    /// A visible binding chosen by `filter`, recorded as used.
    pub(super) fn reference(&mut self, filter: impl Fn(&Binding) -> bool) -> Option<String> {
        let choices: Vec<(usize, Binding)> = self
            .visible()
            .into_iter()
            .filter(|(_, binding)| filter(binding))
            .collect();

        let index = self.pick(choices.len());
        let (depth, binding) = choices.get(index)?.clone();
        self.use_name(&binding.name, depth);
        Some(binding.name)
    }

    pub(super) fn is_async(&self) -> bool {
        self.functions.last().is_some_and(|f| f.is_async)
    }

    pub(super) fn in_function(&self) -> bool {
        self.functions.last().is_some_and(|f| f.in_function)
    }

    pub(super) fn loops(&self) -> u8 {
        self.functions.last().map_or(0, |f| f.loops)
    }

    pub(super) fn enter_loop(&mut self) {
        if let Some(f) = self.functions.last_mut() {
            f.loops = f.loops.saturating_add(1);
        }
    }

    pub(super) fn leave_loop(&mut self) {
        if let Some(f) = self.functions.last_mut() {
            f.loops = f.loops.saturating_sub(1);
        }
    }

    pub(super) fn enter_function(&mut self, is_async: bool) {
        self.functions.push(FunctionContext {
            is_async,
            in_function: true,
            loops: 0,
        });
        self.push_scope();
    }

    pub(super) fn leave_function(&mut self) {
        self.pop_scope();

        if self.functions.len() > 1 {
            self.functions.pop();
        }
    }

    /// While parameters are written: no `await` (S5 and G6), no `return`.
    pub(super) fn set_async(&mut self, is_async: bool) {
        if let Some(f) = self.functions.last_mut() {
            f.is_async = is_async;
        }
    }

    /// A new name no scope has used.
    pub(super) fn fresh(&mut self) -> String {
        let stem_index = self.pick(NAME_STEMS.len());
        let stem = NAME_STEMS.get(stem_index).copied().unwrap_or("x");
        let name = format!("{stem}{}", self.next_name);
        self.next_name += 1;
        name
    }

    /// A name for a new binding here: usually fresh, sometimes one that shadows
    /// an outer binding not referenced in this scope yet (S3 allows shadowing).
    /// The name is hidden until [`Generator::bind`] declares it.
    pub(super) fn binding_name(&mut self, allow_shadow: bool) -> String {
        if allow_shadow && self.chance(24) {
            let choices: Vec<String> = self
                .visible()
                .into_iter()
                // Shadowing a function's own name is legal, but the older SWC
                // emitter in the harness renames such bindings oddly.
                .filter(|(_, binding)| !binding.function)
                .map(|(_, binding)| binding.name)
                .filter(|name| {
                    name != "module" && !self.declared_here(name) && !self.used_here(name)
                })
                .collect();
            let index = self.pick(choices.len());

            if let Some(name) = choices.get(index) {
                let name = name.clone();
                self.hidden.push(name.clone());
                return name;
            }
        }

        let name = self.fresh();
        self.hidden.push(name.clone());
        name
    }

    /// Declares a parameter named with a fresh name.
    pub(super) fn declare_parameter(&mut self, name: &str) {
        self.declare(name, false, false);
    }

    /// `{ … }` as a function body, in the current (function) scope.
    pub(super) fn function_body_block(&mut self) {
        self.punct("{");
        self.block_items(false);
        self.punct("}");
    }

    /// Declares a name chosen by `binding_name` and makes it visible.
    pub(super) fn bind(&mut self, name: &str, mutable: bool) {
        self.hidden.retain(|hidden| hidden != name);
        self.declare(name, mutable, false);
    }

    // ---- program ----

    /// Section 2.2: helpers and constants around exactly one exported `main`.
    pub(super) fn module(mut self) -> Vec<Token> {
        let helper_count = if self.chance(160) {
            1 + self.pick(3)
        } else {
            0
        };
        let mut helpers: Vec<String> = (0..helper_count).map(|_| self.fresh()).collect();

        for name in &helpers {
            self.declare(name, false, true);
        }

        let mut main_written = false;
        let mut items = 0;

        loop {
            if !main_written && (self.exhausted() || self.chance(90)) {
                self.main();
                main_written = true;
            } else if !helpers.is_empty() && self.chance(110) {
                let name = helpers.remove(0);
                self.function_declaration(name);
            } else if self.more(items, 6) {
                self.top_level_lexical();
                items += 1;
            } else if main_written {
                break;
            }
        }

        for name in helpers {
            self.function_declaration(name);
        }

        self.tokens
    }

    /// G5: `export async function main({ … }: CodeContext) { … }`.
    pub(super) fn main(&mut self) {
        self.word("export");
        self.word("async");
        self.glue();
        self.word("function");
        self.word("main");
        self.enter_function(false);
        self.punct("(");
        self.punct("{");

        let mut names: Vec<&str> = Vec::new();

        for name in CONTEXT_NAMES {
            if names.is_empty() && self.chance(250) || self.chance(150) {
                names.push(name);
            }
        }

        // Any order, each at most once.
        if names.len() > 1 && self.chance(60) {
            names.rotate_left(1);
        }

        for (index, name) in names.iter().enumerate() {
            if index > 0 {
                self.punct(",");
            }

            self.word(name);
            self.mark_primary();
            self.declare(name, false, false);
        }

        if !names.is_empty() && self.chance(30) {
            self.punct(",");
        }

        self.punct("}");
        self.punct(":");
        self.in_type = true;
        self.word("CodeContext");
        self.in_type = false;
        self.punct(")");
        self.set_async(true);
        self.punct("{");
        self.block_items(true);
        self.punct("}");
        self.leave_function();
    }

    pub(super) fn top_level_lexical(&mut self) {
        self.lexical_declaration(true);
    }
}
