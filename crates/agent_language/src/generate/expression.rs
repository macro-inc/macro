//! Expression, literal and type productions (sections 2.1, 2.4 and 2.5).

use super::statement::{CONTEXT_NAMES, Generator};
use super::token::TokenKind;

/// Expression levels from loosest to tightest. An expression wanted at one
/// level may be any production of that level or a tighter one; a looser one is
/// parenthesized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Assignment,
    Conditional,
    ShortCircuit,
    And,
    Equality,
    Relational,
    Additive,
    Multiplicative,
    Exponent,
    Unary,
    Member,
    Primary,
}

/// The productions `expression_at` picks from, with their level and weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Production {
    Primary,
    Member,
    Unary,
    Exponent,
    Multiplicative,
    Additive,
    Relational,
    Equality,
    And,
    Or,
    Coalesce,
    Conditional,
    Arrow,
    As,
}

const PRODUCTIONS: [(Production, Level, u8); 14] = [
    (Production::Primary, Level::Primary, 14),
    (Production::Member, Level::Member, 14),
    (Production::Unary, Level::Unary, 4),
    (Production::Exponent, Level::Exponent, 1),
    (Production::Multiplicative, Level::Multiplicative, 2),
    (Production::Additive, Level::Additive, 3),
    (Production::Relational, Level::Relational, 3),
    (Production::Equality, Level::Equality, 3),
    (Production::And, Level::And, 2),
    (Production::Or, Level::ShortCircuit, 2),
    (Production::Coalesce, Level::ShortCircuit, 2),
    (Production::Conditional, Level::Conditional, 2),
    (Production::Arrow, Level::Assignment, 3),
    // `e as T` is written only where a delimiter follows it (a whole
    // argument, element, initializer, ...); anywhere tighter it is
    // parenthesized, so a following `<`, `?` or `[` never reads as type syntax.
    (Production::As, Level::Assignment, 2),
];

/// Property names usable after `.` besides the vocabulary: built-in method
/// names, reserved words (allowed as property names) and plain names.
const MEMBER_NAMES: [&str; 32] = [
    "id", "name", "length", "map", "filter", "find", "push", "slice", "then", "toString",
    "at", "values", "keys", "size", "message", "data", "items", "tasks", "create", "rename",
    "delete", "default", "new", "if", "in", "of", "class", "get", "set", "x", "_private",
    "$ref",
];

/// Type names besides the vocabulary.
const TYPE_NAMES: [&str; 12] = [
    "Task", "Document", "Channel", "Date", "Record", "Map", "Array", "ReadonlyArray",
    "Promise", "AsyncIterable", "Macro", "SimilarTask",
];

const PREDEFINED_TYPES: [&str; 10] = [
    "any", "unknown", "number", "boolean", "string", "void", "null", "undefined", "never",
    "object",
];

/// Patterns valid in every flag combination, for ECMAScript and `regress`.
const REGEX_PATTERNS: [&str; 18] = [
    "a", "ab+c", "^[a-z]+$", "\\d{2,4}", "(foo|bar)", "\\s*", "[^\\/]+", "x?y*", "(?:a)b",
    "\\bword\\b", "[.]", "\\.", "(?<name>\\w+)", "a{3}", "[0-9]", "^$", "\\w+@\\w+", "[\\]]",
];

/// Characters for string, template and comment text: printable ASCII but
/// quotes, backslash, backtick and `$` (added back by escapes).
const TEXT_CHARS: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 !#%&()*+,-./:;<=>?@[]^_{|}~";

const STRING_ESCAPES: [&str; 14] = [
    "\\n", "\\t", "\\r", "\\\\", "\\'", "\\\"", "\\0x", "\\x41", "\\u0041", "\\u{1F600}",
    "\\b", "\\v", "\\q", "\\\n",
];

const TEMPLATE_ESCAPES: [&str; 6] = ["\\n", "\\`", "\\$", "\\\\", "\\u0041", "\\t"];

impl Generator<'_, '_> {
    // ---- entry points ----

    /// `Expression` (an `AssignmentExpression`; there is no comma operator).
    pub(super) fn expression(&mut self) {
        self.expression_at(Level::Assignment, true);
    }

    /// `AssignmentExpression` where a delimiter follows.
    pub(super) fn assignment_expression(&mut self) {
        self.expression_at(Level::Assignment, true);
    }

    /// A name or a literal.
    pub(super) fn leaf_expression(&mut self) {
        self.primary_leaf();
    }

    /// Writes an expression at `level`. A bare arrow is not written where
    /// `bare_arrow` is false (a conditional branch, where TypeScript may read
    /// `(x): T => …` differently).
    fn expression_at(&mut self, level: Level, bare_arrow: bool) {
        if self.exhausted() {
            self.primary_leaf();
            return;
        }

        let weights: Vec<u8> = PRODUCTIONS.iter().map(|(_, _, weight)| *weight).collect();
        let index = self.weighted(&weights);
        let Some(&(mut production, mut natural, _)) = PRODUCTIONS.get(index) else {
            self.primary_leaf();
            return;
        };

        if production == Production::Arrow && self.no_arrow {
            (production, natural) = (Production::Primary, Level::Primary);
        }

        let wrap = natural < level || production == Production::Arrow && !bare_arrow;
        self.depth += 1;

        if wrap {
            self.punct("(");
        }

        self.production(production);

        if wrap {
            self.punct(")");
        }

        self.depth -= 1;
    }

    fn production(&mut self, production: Production) {
        match production {
            Production::Primary => self.primary(),
            Production::Member => self.member_expression(),
            Production::Unary => self.unary(),
            Production::Exponent => {
                // `UpdateExpression ** ExponentiationExpression`: a unary
                // left operand needs parentheses (G6).
                // Deno 2.9.6's type stripper drops the parentheses of
                // `(await e) ** n`, and V8 then refuses the module, so no
                // `await` is written inside the left operand.
                let is_async = self.is_async();
                self.set_async(false);
                self.expression_at(Level::Member, true);
                self.set_async(is_async);
                self.punct("**");
                self.expression_at(Level::Exponent, true);
            }
            Production::Multiplicative => {
                self.binary_chain(&["*", "/", "%"], Level::Exponent);
            }
            Production::Additive => self.binary_chain(&["+", "-"], Level::Multiplicative),
            Production::Relational => self.relational(),
            Production::Equality => {
                self.binary_chain(&["===", "!==", "==", "!="], Level::Relational);
            }
            Production::And => self.binary_chain(&["&&"], Level::Equality),
            Production::Or => self.binary_chain(&["||"], Level::And),
            // `??` never mixes with `||`/`&&` unparenthesized: its operands
            // are equality-level, and a `??` chain under `||` is wrapped.
            Production::Coalesce => self.binary_chain(&["??"], Level::Equality),
            Production::Conditional => {
                self.expression_at(Level::ShortCircuit, true);
                self.punct("?");
                self.expression_at(Level::Assignment, false);
                self.punct(":");
                self.expression_at(Level::Assignment, false);
            }
            Production::Arrow => self.arrow_function(),
            Production::As => {
                self.expression_at(Level::Relational, true);
                self.glue();
                self.word("as");

                if self.chance(40) {
                    self.word("const");
                } else {
                    self.type_annotation_type();
                }
            }
        }
    }

    /// `a op b op c` with operands at `operand`.
    fn binary_chain(&mut self, operators: &[&str], operand: Level) {
        self.expression_at(operand, true);
        let mut count = 0;

        loop {
            let index = self.pick(operators.len());
            self.punct(operators.get(index).copied().unwrap_or("+"));
            self.expression_at(operand, true);
            count += 1;

            if !self.more(count, 3) || !self.chance(60) {
                break;
            }
        }
    }

    /// `<`, `>`, `<=`, `>=` and `instanceof Error`. G4 is enforced after
    /// generation (`token::enforce_angle_rule`).
    fn relational(&mut self) {
        self.expression_at(Level::Additive, true);
        let mut count = 0;

        loop {
            match self.pick(5) {
                0 => {
                    self.word("instanceof");
                    self.word("Error");
                }
                1 => {
                    self.push("<", TokenKind::BinaryLess);
                    self.expression_at(Level::Additive, true);
                }
                2 => {
                    self.push(">", TokenKind::BinaryGreater);
                    self.expression_at(Level::Additive, true);
                }
                3 => {
                    self.punct("<=");
                    self.expression_at(Level::Additive, true);
                }
                _ => {
                    self.punct(">=");
                    self.expression_at(Level::Additive, true);
                }
            }

            count += 1;

            if !self.more(count, 3) || !self.chance(50) {
                break;
            }
        }
    }

    fn unary(&mut self) {
        let can_await = self.is_async();

        match self.weighted(&[2, 2, 2, 3, if can_await { 5 } else { 0 }]) {
            1 => self.punct("+"),
            2 => self.punct("-"),
            3 => self.punct("!"),
            4 => {
                // `await (x => …)`: the older SWC emitter in the harness drops
                // the parentheses (Deno 2.9.6 keeps them), so its tree leg
                // would fail. Awaiting a function is refused by K-AWAIT anyway.
                self.word("await");
                let no_arrow = std::mem::replace(&mut self.no_arrow, true);

                if self.chance(128) {
                    self.primary();
                } else {
                    self.member_expression();
                }

                self.no_arrow = no_arrow;
                return;
            }
            _ => self.word("typeof"),
        }

        self.expression_at(Level::Unary, true);
    }

    // ---- member, call, new ----

    /// A member/call/optional chain: a start, then `.p`, `[e]`, `(args)`,
    /// `!`, `?.p`, `?.[e]` (never `?.(`).
    fn member_expression(&mut self) {
        let start = self.member_start();
        let mut count = 0;
        let mut sdk = start;
        // `Math.PI(…)` calls a value (E-NOTVALUE): no call right after one.
        let mut after_constant = self.ends_in_constant();

        while self.more(count, 4) {
            match self.weighted(&[6, 2, 4, 1, 2, 1, 1]) {
                1 => {
                    self.punct("[");
                    self.expression();
                    self.punct("]");
                }
                2 if !after_constant => self.arguments(),
                3 => {
                    self.glue();
                    self.punct("!");
                }
                4 => {
                    self.punct("?.");
                    self.glue();
                    let name = self.member_name_for(sdk);
                    self.word(&name);
                }
                5 => {
                    self.punct("?.");
                    self.punct("[");
                    self.expression();
                    self.punct("]");
                }
                6 => {
                    // `.map(String)`, `.filter(Boolean)` (S2).
                    self.dot();
                    let (method, callback) = match self.pick(3) {
                        0 => ("map", "String"),
                        1 => ("map", "Number"),
                        _ => ("filter", "Boolean"),
                    };
                    self.word(method);
                    self.punct("(");
                    self.word(callback);
                    self.punct(")");
                    sdk = false;
                }
                _ => {
                    self.dot();
                    let name = self.member_name_for(sdk);
                    self.word(&name);
                }
            }

            after_constant = false;
            count += 1;
        }
    }

    /// Whether the last tokens are an S2 constant (`Math.PI`, `Number.EPSILON`).
    fn ends_in_constant(&self) -> bool {
        let count = self.token_count();
        let text = |back: usize| {
            count
                .checked_sub(back)
                .and_then(|index| self.token_at(index))
                .map(|token| token.text.as_str())
        };
        let constant = matches!(
            text(1),
            Some("PI" | "E" | "MAX_SAFE_INTEGER" | "MIN_SAFE_INTEGER" | "EPSILON")
        );
        constant && text(2) == Some(".") && matches!(text(3), Some("Math" | "Number"))
    }

    /// A call, ending in `(…)`.
    pub(super) fn call_expression(&mut self) {
        let start = self.token_count();
        self.depth += 1;
        self.member_expression();
        self.depth -= 1;

        let ends_in_call = self
            .token_at(self.token_count().saturating_sub(1))
            .is_some_and(|token| token.text == ")" && self.token_count() > start);

        if !ends_in_call {
            if self.ends_in_constant() {
                self.dot();
                self.word("toFixed");
            }

            self.arguments();
        }
    }

    /// What a member chain starts with; true when it is a context name, so
    /// its members come from the vocabulary.
    fn member_start(&mut self) -> bool {
        match self.weighted(&[5, 6, 2, 3, 1, 1]) {
            1 => {
                if let Some(name) = self.reference(|b| CONTEXT_NAMES.contains(&b.name.as_str())) {
                    self.word(&name);
                    self.mark_primary();

                    if name == "module" {
                        // `module.f(args)` is its only form (K-MODULE).
                        self.dot();
                        let member = self.member_name();
                        self.word(&member);
                        self.arguments();
                        return false;
                    }

                    return true;
                }

                self.primary();
                false
            }
            2 => {
                if let Some(name) = self.reference(|b| b.function) {
                    self.word(&name);
                    self.mark_primary();
                    self.arguments();
                } else {
                    self.primary();
                }

                false
            }
            3 => {
                self.builtin();
                false
            }
            4 => {
                self.new_expression();
                false
            }
            5 => {
                self.punct("(");
                self.expression();
                self.punct(")");
                false
            }
            _ => {
                self.primary();
                false
            }
        }
    }

    /// `( )`, `( a, ...b, )`.
    fn arguments(&mut self) {
        self.punct("(");
        let mut count = 0;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            if self.chance(30) {
                self.punct("...");
            }

            self.assignment_expression();
            count += 1;
        }

        if count > 0 && self.chance(20) {
            self.punct(",");
        }

        self.punct(")");
    }

    /// `new Date(…)`, `new Map()`, `new Map<K, V>(e)`, `new Set(e)`,
    /// `new Error(e)` (G8; `Error` takes exactly one argument).
    fn new_expression(&mut self) {
        self.word("new");

        match self.pick(4) {
            0 => {
                self.word("Date");
                self.arguments();
            }
            1 | 2 => {
                let text = if self.chance(128) { "Map" } else { "Set" };
self.word(text);

                if self.chance(60) {
                    self.type_arguments();
                }

                self.punct("(");

                if self.chance(128) {
                    self.assignment_expression();
                }

                self.punct(")");
            }
            _ => {
                self.word("Error");
                self.punct("(");
                self.assignment_expression();
                self.punct(")");
            }
        }
    }

    /// One of the S2 forms.
    fn builtin(&mut self) {
        match self.pick(12) {
            0 => {
                self.word("Math");
                self.dot();

                if self.chance(40) {
                    let text = if self.chance(128) { "PI" } else { "E" };
self.word(text);
                } else {
                    let functions = [
                        "abs", "ceil", "floor", "round", "trunc", "sign", "min", "max", "pow",
                        "sqrt", "cbrt", "log", "log2", "log10", "exp", "hypot", "random",
                    ];
                    let index = self.pick(functions.len());
                    self.word(functions.get(index).copied().unwrap_or("abs"));
                    self.arguments();
                }
            }
            1 => {
                self.word("JSON");
                self.dot();

                if self.chance(128) {
                    self.word("parse");
                    self.call_with(1);
                } else {
                    self.word("stringify");
                    self.punct("(");
                    self.assignment_expression();

                    if self.chance(80) {
                        self.punct(",");
                        self.word("null");
                        self.punct(",");
                        self.push("2", TokenKind::Number);
                    }

                    self.punct(")");
                }
            }
            2 => {
                self.word("Object");
                self.dot();
                let functions = ["keys", "values", "entries", "fromEntries", "assign", "hasOwn"];
                let index = self.pick(functions.len());
                let function = functions.get(index).copied().unwrap_or("keys");
                self.word(function);
                let count = match function {
                    "assign" => 1 + self.pick(3),
                    "hasOwn" => 2,
                    _ => 1,
                };
                self.call_with(count);
            }
            3 => {
                self.word("Array");
                self.dot();

                match self.pick(4) {
                    0 => {
                        self.word("isArray");
                        self.call_with(1);
                    }
                    1 => {
                        self.word("from");
                        self.call_with(1);
                    }
                    2 => {
                        self.word("from");
                        self.punct("(");
                        self.assignment_expression();
                        self.punct(",");
                        self.arrow_function();
                        self.punct(")");
                    }
                    _ => {
                        self.word("of");
                        self.arguments();
                    }
                }
            }
            4 => {
                self.word("Promise");
                self.dot();
                let functions = ["all", "allSettled", "race", "any", "resolve", "reject"];
                let index = self.pick(functions.len());
                self.word(functions.get(index).copied().unwrap_or("all"));
                self.call_with(1);
            }
            5 => {
                self.word("Number");

                match self.pick(3) {
                    0 => self.call_with(1),
                    1 => {
                        self.dot();
                        let names = ["MAX_SAFE_INTEGER", "MIN_SAFE_INTEGER", "EPSILON"];
                        let index = self.pick(names.len());
                        self.word(names.get(index).copied().unwrap_or("EPSILON"));
                    }
                    _ => {
                        self.dot();
                        let names = [
                            "isFinite", "isInteger", "isSafeInteger", "isNaN", "parseFloat",
                            "parseInt",
                        ];
                        let index = self.pick(names.len());
                        self.word(names.get(index).copied().unwrap_or("isNaN"));
                        self.call_with(1);
                    }
                }
            }
            6 => {
                let names = [
                    "String", "Boolean", "parseInt", "parseFloat", "isNaN", "isFinite",
                    "encodeURIComponent", "decodeURIComponent", "encodeURI", "decodeURI",
                ];
                let index = self.pick(names.len());
                self.word(names.get(index).copied().unwrap_or("String"));
                self.call_with(1);
            }
            7 => {
                self.word("Date");
                self.dot();

                match self.pick(3) {
                    0 => {
                        self.word("now");
                        self.call_with(0);
                    }
                    1 => {
                        self.word("parse");
                        self.call_with(1);
                    }
                    _ => {
                        self.word("UTC");
                        self.arguments();
                    }
                }
            }
            8 => {
                self.word("console");
                self.dot();
                let names = ["log", "info", "debug", "warn", "error"];
                let index = self.pick(names.len());
                self.word(names.get(index).copied().unwrap_or("log"));
                self.arguments();
            }
            9 => self.new_expression(),
            10 => {
                // `e instanceof Error` as a parenthesized primary.
                self.punct("(");
                self.expression_at(Level::Additive, true);
                self.word("instanceof");
                self.word("Error");
                self.punct(")");
            }
            _ => {
                let names = ["undefined", "NaN", "Infinity"];
                let index = self.pick(names.len());
                self.word(names.get(index).copied().unwrap_or("undefined"));
                self.mark_primary();
            }
        }
    }

    /// `(a, b)` with exactly `count` arguments.
    fn call_with(&mut self, count: usize) {
        self.punct("(");

        for index in 0..count {
            if index > 0 {
                self.punct(",");
            }

            self.assignment_expression();
        }

        self.punct(")");
    }

    /// A property name after `.`: from the vocabulary when the chain is on an
    /// SDK object, otherwise from the built-in list or the vocabulary.
    fn member_name_for(&mut self, sdk: bool) -> String {
        let vocabulary = &self.config.vocabulary.members;

        if !vocabulary.is_empty() && (sdk || self.chance(80)) {
            let index = self.pick(vocabulary.len());

            if let Some(name) = vocabulary.get(index).cloned()
                && !is_banned(&name)
            {
                return name;
            }
        }

        let index = self.pick(MEMBER_NAMES.len());
        MEMBER_NAMES.get(index).copied().unwrap_or("id").to_string()
    }

    pub(super) fn member_name(&mut self) -> String {
        self.member_name_for(false)
    }

    // ---- primaries ----

    fn primary(&mut self) {
        if self.exhausted() {
            self.primary_leaf();
            return;
        }

        match self.weighted(&[8, 3, 3, 2, 1]) {
            1 => self.array_literal(),
            2 => self.object_literal(),
            3 => self.template_literal(),
            4 => {
                self.punct("(");
                self.expression();
                self.punct(")");
            }
            _ => self.primary_leaf(),
        }
    }

    /// A name in scope (never a function name) or a literal.
    fn primary_leaf(&mut self) {
        let choice = self.weighted(&[3, 6, 3, 1, 1, 1, 1]);

        if choice == 1
            && let Some(name) = self.reference(|b| !b.function && b.name != "module")
        {
            self.word(&name);
            self.mark_primary();
            return;
        }

        match choice {
            2 => self.string_literal(),
            3 => {
                let words = ["null", "true", "false", "undefined", "NaN", "Infinity"];
                let index = self.pick(words.len());
                self.word(words.get(index).copied().unwrap_or("null"));
            }
            4 => self.regex_literal(),
            5 => {
                let text = self.template_text();
                self.push(format!("`{text}`"), TokenKind::TemplateStart);
            }
            _ => self.numeric_literal(),
        }

        self.mark_primary();
    }

    /// `[a, ...b, c,]` (no holes).
    fn array_literal(&mut self) {
        self.punct("[");
        let mut count = 0;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            if self.chance(30) {
                self.punct("...");
            }

            self.assignment_expression();
            count += 1;
        }

        if count > 0 && self.chance(20) {
            self.punct(",");
        }

        self.punct("]");
    }

    /// `{ a: e, b, 'c': e, 1: e, [k]: e, ...s, }`.
    fn object_literal(&mut self) {
        self.punct("{");
        let mut count = 0;

        while self.more(count, 4) {
            if count > 0 {
                self.punct(",");
            }

            match self.weighted(&[5, 3, 1, 2]) {
                1 => {
                    let shorthand = self.reference(|b| {
                        !b.function && b.name != "module" && !CONTEXT_NAMES.contains(&b.name.as_str())
                    });

                    if let Some(name) = shorthand {
                        self.word(&name);
                    } else {
                        self.property_key_name();
                        self.punct(":");
                        self.assignment_expression();
                    }
                }
                2 => {
                    self.punct("[");
                    self.assignment_expression();
                    self.punct("]");
                    self.punct(":");
                    self.assignment_expression();
                }
                3 => {
                    self.punct("...");
                    self.assignment_expression();
                }
                _ => {
                    self.property_key_name();
                    self.punct(":");
                    self.assignment_expression();
                }
            }

            count += 1;
        }

        if count > 0 && self.chance(30) {
            self.punct(",");
        }

        self.punct("}");
    }

    /// A `LiteralPropertyName`: a name (reserved words allowed), a string or a
    /// number, never a G7 name.
    pub(super) fn property_key_name(&mut self) {
        match self.weighted(&[6, 2, 1]) {
            1 => {
                let text = self.string_text('\'');
                self.push(format!("'{text}'"), TokenKind::Str);
            }
            2 => self.numeric_literal(),
            _ => {
                let name = self.member_name();
                self.word(&name);
            }
        }
    }

    /// `` `a${e}b${e}c` ``.
    fn template_literal(&mut self) {
        let head = self.template_text();
        self.push(format!("`{head}${{"), TokenKind::TemplateStart);
        self.expression();
        let mut count = 1;

        while self.more(count, 3) {
            let middle = self.template_text();
            self.push(format!("}}{middle}${{"), TokenKind::TemplateMiddle);
            self.expression();
            count += 1;
        }

        let tail = self.template_text();
        self.push(format!("}}{tail}`"), TokenKind::TemplateTail);
    }

    // ---- arrow functions ----

    /// `x => e`, `async (a: T, { b }) => { … }`.
    fn arrow_function(&mut self) {
        let is_async = self.chance(70);

        if is_async {
            self.word("async");
            self.glue();
        }

        self.enter_function(false);

        if self.chance(70) {
            let name = self.fresh();
            self.word(&name);
            self.declare_parameter(&name);
        } else {
            self.formal_parameters();
        }

        self.glue();
        self.punct("=>");
        self.set_async(is_async);

        if self.chance(90) && !self.exhausted() {
            self.function_body_block();
        } else {
            // A concise body never starts with `{` (it would be a block). The
            // usual `=> ({ … } …)` loses its parentheses in the harness's older
            // SWC emitter, so such a body becomes `=> { return { … } …; }`.
            let start = self.token_count();
            self.expression_at(Level::Assignment, true);

            let starts_with_brace = self
                .token_at(start)
                .is_some_and(|token| token.kind == TokenKind::Punct && token.text == "{");

            if starts_with_brace {
                self.block_return_from(start);
            }
        }

        self.leave_function();
    }

    // ---- literals ----

    fn numeric_literal(&mut self) {
        let text = match self.pick(8) {
            0 => format!("{}", self.pick(10)),
            1 => self.digits(true),
            2 => format!("{}.{}", self.digits(false), self.pick(100)),
            3 => format!("{}.", self.digits(false)),
            4 => format!(".{}", self.pick(1000)),
            5 => {
                let sign = ["", "+", "-"];
                let index = self.pick(sign.len());
                let marker = if self.chance(128) { "e" } else { "E" };
                format!(
                    "{}{marker}{}{}",
                    self.digits(false),
                    sign.get(index).copied().unwrap_or(""),
                    self.pick(30)
                )
            }
            6 => {
                let prefixes = ["0x", "0X", "0o", "0O", "0b", "0B"];
                let index = self.pick(prefixes.len());
                let prefix = prefixes.get(index).copied().unwrap_or("0x");
                let alphabet: &[u8] = match prefix {
                    "0x" | "0X" => b"0123456789abcdefABCDEF",
                    "0o" | "0O" => b"01234567",
                    _ => b"01",
                };
                let mut text = prefix.to_string();
                let count = 1 + self.pick(4);

                for position in 0..count {
                    if position > 0 && self.chance(20) {
                        text.push('_');
                    }

                    let digit = alphabet.get(self.pick(alphabet.len())).copied().unwrap_or(b'0');
                    text.push(char::from(digit));
                }

                text
            }
            _ => format!("{}", u32::from(self.byte()) * 1000 + u32::from(self.byte())),
        };

        self.push(text, TokenKind::Number);
    }

    /// A decimal integer without a leading zero, maybe with `_` separators.
    fn digits(&mut self, separators: bool) -> String {
        let mut text = format!("{}", 1 + self.pick(9));
        let count = self.pick(5);

        for _ in 0..count {
            if separators && self.chance(40) {
                text.push('_');
            }

            text.push(char::from(b'0' + u8::try_from(self.pick(10)).unwrap_or(0)));
        }

        text
    }

    fn string_literal(&mut self) {
        let quote = if self.chance(128) { '\'' } else { '"' };
        let text = self.string_text(quote);
        self.push(format!("{quote}{text}{quote}"), TokenKind::Str);
    }

    /// String contents for `quote`. Never `--` or `<!` (so the source never
    /// holds `-->` or `<!--`).
    fn string_text(&mut self, quote: char) -> String {
        let mut text = String::new();
        let count = self.pick(12);

        for _ in 0..count {
            if self.chance(30) {
                let index = self.pick(STRING_ESCAPES.len());
                let escape = STRING_ESCAPES.get(index).copied().unwrap_or("\\n");

                // The other quote needs no escape, but an escaped one is fine.
                if escape == "\\'" && quote == '"' || escape == "\\\"" && quote == '\'' {
                    text.push_str("\\\\");
                } else {
                    text.push_str(escape);
                }
            } else {
                self.push_text_char(&mut text);
            }
        }

        text
    }

    /// Template text: no backtick, backslash or `$` except as escapes.
    fn template_text(&mut self) -> String {
        let mut text = String::new();
        let count = self.pick(10);

        for _ in 0..count {
            match self.weighted(&[10, 2, 1]) {
                1 => {
                    let index = self.pick(TEMPLATE_ESCAPES.len());
                    text.push_str(TEMPLATE_ESCAPES.get(index).copied().unwrap_or("\\n"));
                }
                2 => text.push('\n'),
                _ => self.push_text_char(&mut text),
            }
        }

        text
    }

    fn push_text_char(&mut self, text: &mut String) {
        let index = self.pick(TEXT_CHARS.len());
        let mut c = char::from(TEXT_CHARS.get(index).copied().unwrap_or(b'a'));
        let last = text.chars().last();

        if (c == '-' && last == Some('-')) || (c == '!' && last == Some('<')) {
            c = '_';
        }

        text.push(c);
    }

    /// `/pattern/flags`: at most one of each flag, not both `u` and `v`.
    fn regex_literal(&mut self) {
        let index = self.pick(REGEX_PATTERNS.len());
        let pattern = REGEX_PATTERNS.get(index).copied().unwrap_or("a");
        let mut flags = String::new();

        for flag in ['d', 'g', 'i', 'm', 's', 'u', 'v', 'y'] {
            let conflicts = flag == 'v' && flags.contains('u');

            if !conflicts && self.chance(if flag == 'v' { 12 } else { 40 }) {
                flags.push(flag);
            }
        }

        self.push(format!("/{pattern}/{flags}"), TokenKind::Regex);
    }

    // ---- types ----

    /// A `Type` written in type position.
    pub(super) fn type_annotation_type(&mut self) {
        let outer = self.in_type;
        self.in_type = true;
        self.depth += 1;
        self.union_type();
        self.depth -= 1;
        self.in_type = outer;
    }

    /// `A | B | C` (no leading `|`).
    fn union_type(&mut self) {
        self.primary_type();
        let mut count = 1;

        while self.more(count, 3) && self.chance(50) {
            self.punct("|");
            self.primary_type();
            count += 1;
        }
    }

    fn primary_type(&mut self) {
        if self.exhausted() {
            self.predefined_type();
            return;
        }

        self.depth += 1;

        match self.weighted(&[4, 6, 2, 1, 1, 1, 1]) {
            1 => self.type_reference(),
            2 => {
                // `T[]`: the element is a primary type; no line break before `[`.
                self.primary_type();
                self.glue();
                self.punct("[");
                self.punct("]");
            }
            3 => {
                self.punct("[");
                let mut count = 0;

                while self.more(count, 3) {
                    if count > 0 {
                        self.punct(",");
                    }

                    self.union_type();
                    count += 1;
                }

                self.punct("]");
            }
            4 => self.object_type(),
            5 => match self.pick(4) {
                0 => self.string_literal(),
                1 => self.numeric_literal(),
                2 => {
                    self.punct("-");
                    self.numeric_literal();
                }
                _ => {
                    let text = if self.chance(128) { "true" } else { "false" };
                    self.word(text);
                }
            },
            6 => {
                self.punct("(");
                self.union_type();
                self.punct(")");
            }
            _ => self.predefined_type(),
        }

        self.depth -= 1;
    }

    fn predefined_type(&mut self) {
        let index = self.pick(PREDEFINED_TYPES.len());
        self.word(PREDEFINED_TYPES.get(index).copied().unwrap_or("string"));
    }

    /// `Name` or `Name<A, B>` (no line break before `<`).
    fn type_reference(&mut self) {
        let vocabulary = &self.config.vocabulary.types;
        let name = if !vocabulary.is_empty() && self.chance(140) {
            let index = self.pick(vocabulary.len());
            vocabulary.get(index).cloned()
        } else {
            None
        };
        let name = name.unwrap_or_else(|| {
            let index = self.pick(TYPE_NAMES.len());
            TYPE_NAMES.get(index).copied().unwrap_or("Task").to_string()
        });
        self.word(&name);

        if self.chance(70) && !self.exhausted() {
            self.type_arguments();
        }
    }

    /// `<A, B>`, glued to what it follows.
    fn type_arguments(&mut self) {
        let outer = self.in_type;
        self.in_type = true;
        self.glue();
        self.punct("<");
        self.union_type();

        if self.chance(60) {
            self.punct(",");
            self.union_type();
        }

        self.punct(">");
        self.in_type = outer;
    }

    /// `{ a: A; 'b'?: B, 1: C }`.
    fn object_type(&mut self) {
        self.punct("{");
        let mut count = 0;

        while self.more(count, 3) {
            if count > 0 {
                let text = if self.chance(128) { ";" } else { "," };
self.punct(text);
            }

            self.property_key_name();

            if self.chance(60) {
                self.punct("?");
            }

            self.punct(":");
            self.union_type();
            count += 1;
        }

        if count > 0 && self.chance(60) {
            let text = if self.chance(128) { ";" } else { "," };
self.punct(text);
        }

        self.punct("}");
    }
}

fn is_banned(name: &str) -> bool {
    crate::table::BANNED_NAMES.contains(&name)
}
