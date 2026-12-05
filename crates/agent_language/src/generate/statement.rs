//! The generator's state, its scopes, and the program, declaration and
//! statement productions (sections 2.2 and 2.3).

use std::collections::BTreeSet;

use arbitrary::Unstructured;

use super::Config;
use super::token::{Token, TokenKind};

/// The names `main`'s parameter may hold (G5).
pub(super) const CONTEXT_NAMES: [&str; 4] = ["macro", "session", "execution", "module"];

/// Stems of generated binding names; a counter keeps every name unique.
const NAME_STEMS: [&str; 16] = [
    "item", "task", "doc", "x", "n", "list", "acc", "row", "name", "total", "_tmp", "$v",
    "value", "ok", "i", "Data",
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
    statement_next: bool,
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
    fn bracket_from(&mut self, start: usize) {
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

    fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }

    fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    fn declare(&mut self, name: &str, mutable: bool, function: bool) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.bindings.push(Binding {
                name: name.to_string(),
                mutable,
                function,
            });
        }
    }

    fn declared_here(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.bindings.iter().any(|b| b.name == name))
    }

    fn used_here(&self, name: &str) -> bool {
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

    fn in_function(&self) -> bool {
        self.functions.last().is_some_and(|f| f.in_function)
    }

    fn loops(&self) -> u8 {
        self.functions.last().map_or(0, |f| f.loops)
    }

    fn enter_loop(&mut self) {
        if let Some(f) = self.functions.last_mut() {
            f.loops = f.loops.saturating_add(1);
        }
    }

    fn leave_loop(&mut self) {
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
    fn binding_name(&mut self, allow_shadow: bool) -> String {
        if allow_shadow && self.chance(24) {
            let choices: Vec<String> = self
                .visible()
                .into_iter()
                // Shadowing a function's own name is legal, but the older SWC
                // emitter in the harness renames such bindings oddly.
                .filter(|(_, binding)| !binding.function)
                .map(|(_, binding)| binding.name)
                .filter(|name| name != "module" && !self.declared_here(name) && !self.used_here(name))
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
    fn bind(&mut self, name: &str, mutable: bool) {
        self.hidden.retain(|hidden| hidden != name);
        self.declare(name, mutable, false);
    }

    // ---- program ----

    /// Section 2.2: helpers and constants around exactly one exported `main`.
    pub(super) fn module(mut self) -> Vec<Token> {
        let helper_count = if self.chance(160) { 1 + self.pick(3) } else { 0 };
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
    fn main(&mut self) {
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

    fn top_level_lexical(&mut self) {
        self.lexical_declaration(true);
    }

    // ---- declarations ----

    /// `function f(…): T { … }` or the async form; `name` is already declared.
    pub(super) fn function_declaration(&mut self, name: String) {
        let is_async = self.chance(110);

        if is_async {
            self.word("async");
            self.glue();
        }

        self.word("function");
        self.word(&name);
        self.enter_function(false);
        self.formal_parameters();

        if self.chance(70) {
            self.punct(":");
            self.type_annotation_type();
        }

        self.set_async(is_async);
        self.punct("{");
        self.block_items(false);
        self.punct("}");
        self.leave_function();
    }

    /// `( FormalParameters )`, declared in the current (function) scope.
    pub(super) fn formal_parameters(&mut self) {
        self.punct("(");
        let mut count = 0;
        let mut optional_seen = false;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            self.formal_parameter(&mut optional_seen);
            count += 1;
        }

        if count > 0 && self.chance(20) {
            self.punct(",");
        }

        self.punct(")");
    }

    /// `x`, `x?: T`, `x: T = e`, or a pattern with an optional type. Once one
    /// parameter is optional, the rest are optional or have a default.
    fn formal_parameter(&mut self, optional_seen: &mut bool) {
        match self.weighted(&[6, 2, 2]) {
            1 => {
                let names = self.binding_pattern(false);

                if self.chance(100) {
                    self.punct(":");
                    self.type_annotation_type();
                }

                for name in names {
                    self.bind(&name, false);
                }
            }
            2 => {
                let name = self.binding_name(true);
                self.word(&name);
                self.punct("?");
                *optional_seen = true;

                if self.chance(160) {
                    self.punct(":");
                    self.type_annotation_type();
                }

                self.bind(&name, false);
            }
            _ => {
                let name = self.binding_name(true);
                self.word(&name);

                if self.chance(140) {
                    self.punct(":");
                    self.type_annotation_type();
                }

                if *optional_seen || self.chance(40) {
                    self.punct("=");
                    self.assignment_expression();
                }

                self.bind(&name, false);
            }
        }
    }

    /// `const`/`let` with one or more bindings and `;`.
    fn lexical_declaration(&mut self, allow_shadow: bool) {
        self.statement_next = true;
        let mutable = self.chance(110);
        self.word(if mutable { "let" } else { "const" });
        self.binding_list(mutable, allow_shadow);
        self.punct(";");
    }

    fn binding_list(&mut self, mutable: bool, allow_shadow: bool) {
        let mut count = 0;

        loop {
            if count > 0 {
                self.punct(",");
            }

            self.lexical_binding(mutable, allow_shadow);
            count += 1;

            if !self.more(count, 3) || !self.chance(60) {
                break;
            }
        }
    }

    /// `x: T = e`, `x` (a `let` only), or `pattern: T = e`.
    fn lexical_binding(&mut self, mutable: bool, allow_shadow: bool) {
        if self.chance(50) && !self.exhausted() {
            let names = self.binding_pattern(allow_shadow);

            if self.chance(40) {
                self.punct(":");
                self.type_annotation_type();
            }

            self.punct("=");
            self.assignment_expression();

            for name in names {
                self.bind(&name, mutable);
            }

            return;
        }

        let name = self.binding_name(allow_shadow);
        self.word(&name);

        if self.chance(70) {
            self.punct(":");
            self.type_annotation_type();
        }

        if !mutable || self.chance(220) {
            self.punct("=");
            self.assignment_expression();
        }

        self.bind(&name, mutable);
    }

    /// An object or array binding pattern; returns the names it binds (hidden
    /// until the caller binds them).
    pub(super) fn binding_pattern(&mut self, allow_shadow: bool) -> Vec<String> {
        let mut names = Vec::new();
        self.depth += 1;

        if self.chance(128) {
            self.object_binding_pattern(allow_shadow, &mut names);
        } else {
            self.array_binding_pattern(allow_shadow, &mut names);
        }

        self.depth -= 1;
        names
    }

    fn object_binding_pattern(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
        self.punct("{");
        let mut count = 0;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            if self.chance(70) {
                self.property_key_name();
                self.punct(":");
                self.binding_element(allow_shadow, names);
            } else {
                let name = self.binding_name(allow_shadow);
                self.word(&name);
                names.push(name);
                self.optional_default();
            }

            count += 1;
        }

        if self.chance(40) {
            if count > 0 {
                self.punct(",");
            }

            self.punct("...");
            let name = self.binding_name(allow_shadow);
            self.word(&name);
            names.push(name);
        } else if count > 0 && self.chance(20) {
            self.punct(",");
        }

        self.punct("}");
    }

    fn array_binding_pattern(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
        self.punct("[");
        let mut count = 0;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            // An elision leaves the position empty.
            if !self.chance(30) {
                self.binding_element(allow_shadow, names);
            }

            count += 1;
        }

        if self.chance(50) {
            if count > 0 {
                self.punct(",");
            }

            self.punct("...");
            let name = self.binding_name(allow_shadow);
            self.word(&name);
            names.push(name);
        } else if count > 0 && self.chance(20) {
            self.punct(",");
        }

        self.punct("]");
    }

    /// `x = e`, or a nested pattern with an optional default.
    fn binding_element(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
        if self.chance(40) && !self.exhausted() {
            names.extend(self.binding_pattern(allow_shadow));
        } else {
            let name = self.binding_name(allow_shadow);
            self.word(&name);
            names.push(name);
        }

        self.optional_default();
    }

    fn optional_default(&mut self) {
        if self.chance(40) {
            self.punct("=");
            self.assignment_expression();
        }
    }

    // ---- statements ----

    /// The statements of a block or function body, in the current scope.
    /// Function declarations are hoisted: their names are declared first and
    /// they may be called from anywhere in the block.
    fn block_items(&mut self, is_main: bool) {
        let function_count = if self.chance(50) && !self.exhausted() {
            1 + self.pick(2)
        } else {
            0
        };
        let mut functions: Vec<String> = (0..function_count).map(|_| self.fresh()).collect();

        for name in &functions {
            self.declare(name, false, true);
        }

        let mut count = 0;
        self.depth += 1;

        while self.more(count, 8) {
            if !functions.is_empty() && self.chance(60) {
                let name = functions.remove(0);
                self.statement_next = true;
                self.function_declaration(name);
            } else {
                self.statement(true);
            }

            count += 1;
        }

        for name in functions {
            self.statement_next = true;
            self.function_declaration(name);
        }

        if is_main && self.chance(180) {
            self.main_result();
        }

        self.depth -= 1;
    }

    /// `return { data: … };` as main returns it (K-RESULT), so the analyzer
    /// gets past its last check.
    fn main_result(&mut self) {
        self.statement_next = true;
        self.word("return");
        self.glue();
        self.punct("{");
        self.word("data");
        self.punct(":");
        self.assignment_expression();
        self.punct("}");
        self.punct(";");
    }

    /// One statement; a declaration only where `allow_declaration`.
    fn statement(&mut self, allow_declaration: bool) {
        self.statement_next = true;

        let can_return = self.in_function();
        let in_loop = self.loops() > 0;
        let is_async = self.is_async();
        let room = !self.exhausted();

        let weights = [
            1,                                            // empty
            if room { 10 } else { 4 },                    // expression
            if allow_declaration { 10 } else { 0 },       // lexical declaration
            if room { 4 } else { 0 },                     // if
            if room { 2 } else { 0 },                     // block
            if room { 1 } else { 0 },                     // while
            if room { 2 } else { 0 },                     // for
            if room { 3 } else { 0 },                     // for-of
            if room && is_async { 2 } else { 0 },         // for await
            if room { 2 } else { 0 },                     // try
            if can_return { 2 } else { 0 },               // return
            1,                                            // throw
            if in_loop { 2 } else { 0 },                  // break / continue
        ];

        match self.weighted(&weights) {
            1 => self.expression_statement(),
            2 => self.lexical_declaration(true),
            3 => self.if_statement(),
            4 => self.block_statement(),
            5 => self.while_statement(),
            6 => self.for_statement(),
            7 => self.for_of_statement(false),
            8 => self.for_of_statement(true),
            9 => self.try_statement(),
            10 => self.return_statement(),
            11 => self.throw_statement(),
            12 => self.jump_statement(),
            _ => self.punct(";"),
        }
    }

    fn block_statement(&mut self) {
        self.push_scope();
        self.punct("{");
        self.block_items(false);
        self.punct("}");
        self.pop_scope();
    }

    /// A statement under `if`, `while` or `for`: never a declaration.
    fn sub_statement(&mut self) {
        self.depth += 1;
        self.statement(false);
        self.depth -= 1;
    }

    fn if_statement(&mut self) {
        self.word("if");
        self.punct("(");
        self.expression();
        self.punct(")");
        self.sub_statement();

        if self.chance(90) {
            self.word("else");
            self.sub_statement();
        }
    }

    fn while_statement(&mut self) {
        self.word("while");
        self.punct("(");
        self.expression();
        self.punct(")");
        self.enter_loop();
        self.sub_statement();
        self.leave_loop();
    }

    /// `for (let i = …; test; update) body`.
    fn for_statement(&mut self) {
        self.word("for");
        self.punct("(");
        self.push_scope();
        let mutable = self.chance(200);
        self.word(if mutable { "let" } else { "const" });
        self.binding_list(mutable, false);
        self.punct(";");

        if self.chance(200) {
            self.expression();
        }

        self.punct(";");

        if self.chance(200) {
            self.for_update();
        }

        self.punct(")");
        self.enter_loop();
        self.sub_statement();
        self.leave_loop();
        self.pop_scope();
    }

    /// The update clause: an assignment, an update or any expression (G3).
    fn for_update(&mut self) {
        match self.weighted(&[2, 3, 2]) {
            1 => {
                if !self.update_expression() {
                    self.expression();
                }
            }
            2 => {
                if !self.assignment() {
                    self.expression();
                }
            }
            _ => self.expression(),
        }
    }

    /// `for (const x of e)`, `for await (let { a } of e)`.
    fn for_of_statement(&mut self, is_await: bool) {
        self.word("for");

        if is_await {
            self.word("await");
        }

        self.punct("(");
        self.push_scope();
        let mutable = self.chance(60);
        self.word(if mutable { "let" } else { "const" });

        let names = if self.chance(50) {
            self.binding_pattern(false)
        } else {
            let name = self.binding_name(false);
            self.word(&name);
            vec![name]
        };

        self.word("of");
        self.assignment_expression();

        for name in names {
            self.bind(&name, mutable);
        }

        self.punct(")");
        self.enter_loop();
        self.sub_statement();
        self.leave_loop();
        self.pop_scope();
    }

    fn try_statement(&mut self) {
        self.word("try");
        self.block_statement();
        let catch = self.chance(200);

        if catch {
            self.word("catch");
            self.push_scope();

            if self.chance(200) {
                self.punct("(");
                let name = self.binding_name(true);
                self.word(&name);

                if self.chance(60) {
                    self.punct(":");
                    self.in_type = true;
                    let text = if self.chance(128) { "unknown" } else { "any" };
self.word(text);
                    self.in_type = false;
                }

                self.punct(")");
                self.bind(&name, false);
            }

            // The catch parameter and the block share one scope (G6).
            self.punct("{");
            self.block_items(false);
            self.punct("}");
            self.pop_scope();
        }

        if !catch || self.chance(60) {
            self.word("finally");
            self.block_statement();
        }
    }

    fn return_statement(&mut self) {
        self.word("return");
        self.glue();

        if self.chance(200) {
            self.expression();
        } else {
            self.glue();
        }

        self.punct(";");
    }

    fn throw_statement(&mut self) {
        self.word("throw");
        self.glue();
        self.expression();
        self.punct(";");
    }

    fn jump_statement(&mut self) {
        let text = if self.chance(128) { "break" } else { "continue" };
self.word(text);
        self.glue();
        self.punct(";");
    }

    /// An expression statement: never starting with `{` (it would be a block).
    fn expression_statement(&mut self) {
        let start = self.token_count();

        let written = match self.weighted(&[2, 5, 4, 2, 2]) {
            1 => self.call_statement(),
            2 => self.assignment(),
            3 => self.update_expression(),
            4 => {
                self.expression();
                true
            }
            _ => false,
        };

        if !written {
            self.leaf_expression();
        }

        let starts_with_brace = self
            .token_at(start)
            .is_some_and(|token| token.kind == TokenKind::Punct && token.text == "{");

        // `({ … } …);` loses its parentheses in the harness's older SWC
        // emitter; `[{ … } …];` keeps the statement an expression.
        if starts_with_brace {
            self.bracket_from(start);
        }

        self.punct(";");
    }

    /// `name op e`, or `a.b op e` / `a[i] op e`: the whole of a statement or
    /// a `for` update (G3). Targets are `let` names (S4) or member reads.
    fn assignment(&mut self) -> bool {
        if !self.assignment_target() {
            return false;
        }

        let operators = [
            "=", "+=", "-=", "*=", "/=", "%=", "**=", "&&=", "||=", "??=",
        ];
        let index = if self.chance(128) { 0 } else { self.pick(operators.len()) };
        self.punct(operators.get(index).copied().unwrap_or("="));
        self.assignment_expression();
        true
    }

    /// `x++`, `x--`, `++x`, `--x` on a `let` name or a member.
    fn update_expression(&mut self) -> bool {
        let operator = if self.chance(128) { "++" } else { "--" };

        let has_target = self.visible().iter().any(|(_, binding)| !binding.function);

        if has_target && self.chance(128) {
            self.punct(operator);
            return self.assignment_target();
        }

        if !self.assignment_target() {
            return false;
        }

        self.glue();
        self.punct(operator);
        true
    }

    /// A `let` name, or `name.p` / `name[e]` / `name.a.b` (never optional).
    fn assignment_target(&mut self) -> bool {
        if self.chance(150)
            && let Some(name) = self.reference(|b| b.mutable && !b.function)
        {
            self.word(&name);
            self.mark_primary();
            return true;
        }

        let Some(name) = self.reference(|b| !b.function) else {
            return false;
        };

        self.word(&name);
        self.mark_primary();
        let mut steps = 0;

        loop {
            if self.chance(170) {
                self.dot();
                let member = self.member_name();
                self.word(&member);
            } else {
                self.punct("[");
                self.expression();
                self.punct("]");
            }

            steps += 1;

            if !self.more(steps, 3) || !self.chance(60) {
                break;
            }
        }

        true
    }

    /// A call: `f(…)`, `x.m(…)`, `await x.m(…)`.
    fn call_statement(&mut self) -> bool {
        if self.is_async() && self.chance(120) {
            self.word("await");
        }

        self.call_expression();
        true
    }
}
