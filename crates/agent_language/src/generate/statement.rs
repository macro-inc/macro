//! Declaration and statement productions (section 2.3).

use super::generator::Generator;

impl Generator<'_, '_> {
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
    pub(super) fn formal_parameter(&mut self, optional_seen: &mut bool) {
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
    pub(super) fn lexical_declaration(&mut self, allow_shadow: bool) {
        self.statement_next = true;
        let mutable = self.chance(110);
        self.word(if mutable { "let" } else { "const" });
        self.binding_list(mutable, allow_shadow);
        self.punct(";");
    }

    pub(super) fn binding_list(&mut self, mutable: bool, allow_shadow: bool) {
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
    pub(super) fn lexical_binding(&mut self, mutable: bool, allow_shadow: bool) {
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

    pub(super) fn object_binding_pattern(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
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

    pub(super) fn array_binding_pattern(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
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
    pub(super) fn binding_element(&mut self, allow_shadow: bool, names: &mut Vec<String>) {
        if self.chance(40) && !self.exhausted() {
            names.extend(self.binding_pattern(allow_shadow));
        } else {
            let name = self.binding_name(allow_shadow);
            self.word(&name);
            names.push(name);
        }

        self.optional_default();
    }

    pub(super) fn optional_default(&mut self) {
        if self.chance(40) {
            self.punct("=");
            self.assignment_expression();
        }
    }

    // ---- statements ----

    /// The statements of a block or function body, in the current scope.
    /// Function declarations are hoisted: their names are declared first and
    /// they may be called from anywhere in the block.
    pub(super) fn block_items(&mut self, is_main: bool) {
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
    pub(super) fn main_result(&mut self) {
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
    pub(super) fn statement(&mut self, allow_declaration: bool) {
        self.statement_next = true;

        let can_return = self.in_function();
        let in_loop = self.loops() > 0;
        let is_async = self.is_async();
        let room = !self.exhausted();

        let weights = [
            1,                                      // empty
            if room { 10 } else { 4 },              // expression
            if allow_declaration { 10 } else { 0 }, // lexical declaration
            if room { 4 } else { 0 },               // if
            if room { 2 } else { 0 },               // block
            if room { 1 } else { 0 },               // while
            if room { 2 } else { 0 },               // for
            if room { 3 } else { 0 },               // for-of
            if room && is_async { 2 } else { 0 },   // for await
            if room { 2 } else { 0 },               // try
            if can_return { 2 } else { 0 },         // return
            1,                                      // throw
            if in_loop { 2 } else { 0 },            // break / continue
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

    pub(super) fn block_statement(&mut self) {
        self.push_scope();
        self.punct("{");
        self.block_items(false);
        self.punct("}");
        self.pop_scope();
    }

    /// A statement under `if`, `while` or `for`: never a declaration.
    pub(super) fn sub_statement(&mut self) {
        self.depth += 1;
        self.statement(false);
        self.depth -= 1;
    }

    pub(super) fn if_statement(&mut self) {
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

    pub(super) fn while_statement(&mut self) {
        self.word("while");
        self.punct("(");
        self.expression();
        self.punct(")");
        self.enter_loop();
        self.sub_statement();
        self.leave_loop();
    }

    /// `for (let i = …; test; update) body`.
    pub(super) fn for_statement(&mut self) {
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
    pub(super) fn for_update(&mut self) {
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
    pub(super) fn for_of_statement(&mut self, is_await: bool) {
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

    pub(super) fn try_statement(&mut self) {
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

    pub(super) fn return_statement(&mut self) {
        self.word("return");
        self.glue();

        if self.chance(200) {
            self.expression();
        } else {
            self.glue();
        }

        self.punct(";");
    }

    pub(super) fn throw_statement(&mut self) {
        self.word("throw");
        self.glue();
        self.expression();
        self.punct(";");
    }

    pub(super) fn jump_statement(&mut self) {
        let text = if self.chance(128) {
            "break"
        } else {
            "continue"
        };
        self.word(text);
        self.glue();
        self.punct(";");
    }

    /// An expression statement: never starting with `{` (it would be a block).
    pub(super) fn expression_statement(&mut self) {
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

        let starts_with_brace = self.starts_with_brace(start);

        // `({ … } …);` loses its parentheses in the harness's older SWC
        // emitter; `[{ … } …];` keeps the statement an expression.
        if starts_with_brace {
            self.bracket_from(start);
        }

        self.punct(";");
    }

    /// `name op e`, or `a.b op e` / `a[i] op e`: the whole of a statement or
    /// a `for` update (G3). Targets are `let` names (S4) or member reads.
    pub(super) fn assignment(&mut self) -> bool {
        if !self.assignment_target() {
            return false;
        }

        let operators = [
            "=", "+=", "-=", "*=", "/=", "%=", "**=", "&&=", "||=", "??=",
        ];
        let index = if self.chance(128) {
            0
        } else {
            self.pick(operators.len())
        };
        self.punct(operators.get(index).copied().unwrap_or("="));
        self.assignment_expression();
        true
    }

    /// `x++`, `x--`, `++x`, `--x` on a `let` name or a member.
    pub(super) fn update_expression(&mut self) -> bool {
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
    pub(super) fn assignment_target(&mut self) -> bool {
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
    pub(super) fn call_statement(&mut self) -> bool {
        let awaited = self.is_async() && self.chance(120);
        let no_arrow = self.no_arrow;

        if awaited {
            self.word("await");
            self.no_arrow = true;
        }

        self.call_expression();
        self.no_arrow = no_arrow;
        true
    }
}
