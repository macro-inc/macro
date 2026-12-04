//! 2.2 Program and 2.3 statements and declarations.

use super::lexical::is_reserved;
use super::{PResult, Parser, cut};
use crate::ast::{
    BindingTarget, Block, CatchClause, CatchParameter, FunctionDeclaration, LetOrConst,
    LexicalBinding, LexicalDeclaration, Module, ModuleItem, Statement, StatementKind,
};
use crate::diagnostic::ErrorCode;

/// Words that start a TypeScript declaration 2.5 removes, when a name
/// follows on the same line.
const TYPE_DECLARATION_WORDS: &[&str] = &[
    "type",
    "interface",
    "enum",
    "namespace",
    "module",
    "declare",
    "abstract",
];

impl<'a> Parser<'a> {
    /// `Module : ModuleBody`, `ModuleBody : ModuleItemList`.
    pub(crate) fn module(&self, i: &'a str) -> PResult<'a, Module> {
        if i.starts_with("#!") {
            let line_end = i
                .find(super::lexical::is_line_terminator)
                .unwrap_or(i.len());
            return self.refuse(
                ErrorCode::Comment,
                0,
                line_end,
                "a hashbang line `#!`",
                "a module has no hashbang",
                Some("remove the first line".to_string()),
            );
        }
        let (mut rest, ()) = self.ws(i)?;
        let mut items = Vec::new();
        while !rest.is_empty() {
            let (after, item) = self.module_item(rest)?;
            items.push(item);
            rest = after;
        }
        let span = self.span(0, self.src.len());
        Ok((rest, Module { items, span }))
    }

    /// `ModuleItem : ExportDeclaration | HoistableDeclaration | LexicalDeclaration`.
    pub(crate) fn module_item(&self, i: &'a str) -> PResult<'a, ModuleItem> {
        let start = self.offset(i);
        match self.peek_word(i) {
            Some("export") => return self.export_declaration(i),
            Some("function") => {
                let (rest, function) = self.function_declaration(i)?;
                return Ok((rest, ModuleItem::Function(function)));
            }
            Some("async") if self.async_function_follows(i)? => {
                let (rest, function) = self.function_declaration(i)?;
                return Ok((rest, ModuleItem::Function(function)));
            }
            Some("let" | "const") => {
                let (rest, declaration) = self.lexical_declaration(i)?;
                return Ok((rest, ModuleItem::Lexical(declaration)));
            }
            _ => {}
        }
        self.statement_refusal(i)?;

        let (_, end) = self.describe_token(start);
        self.refuse(
            ErrorCode::TopLevel,
            start,
            end,
            "a statement outside any function",
            "nothing runs before `main` except the initializers of top-level `const`s and `let`s",
            Some("move it into `main` or a helper function".to_string()),
        )
    }

    /// Whether `async` at `i` starts `async function` on one line.
    fn async_function_follows(&self, i: &'a str) -> Result<bool, nom::Err<super::PError>> {
        let (after, _) = self.keyword(i, "async")?;
        Ok(self.at_word(after, "function") && !self.newline_before(self.offset(after)))
    }

    /// `ExportDeclaration : export AsyncFunctionDeclaration`.
    pub(crate) fn export_declaration(&self, i: &'a str) -> PResult<'a, ModuleItem> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "export")?;
        if self.at_word(rest, "async") && self.async_function_follows(rest)? {
            let (rest, function) = self.function_declaration(rest)?;
            let span = self.span(start, self.end_of(rest));
            return Ok((
                rest,
                ModuleItem::Export {
                    export: self.span(start, start + 6),
                    function,
                    span,
                },
            ));
        }
        let (word, end) = self.describe_token(self.offset(rest));
        self.refuse(
            ErrorCode::Export,
            start,
            end,
            format!("`export` followed by {word}"),
            "the host imports exactly `main`, declared as `export async function main`",
            Some("export async function main({ macro }: CodeContext) { … }, and declare helpers without `export`".to_string()),
        )
    }

    /// The refusal productions at statement start: removed statements and
    /// declarations, each with its own code. Returns `Ok` when none applies.
    fn statement_refusal(&self, i: &'a str) -> Result<(), nom::Err<super::PError>> {
        let start = self.offset(i);
        if i.starts_with('@') {
            return Err(self.fatal(
                ErrorCode::Decorator,
                start,
                start + 1,
                "a decorator `@`",
                "it is not part of this language",
                Some("call the function directly".to_string()),
            ));
        }
        let Some(word) = self.peek_word(i) else {
            return Ok(());
        };
        let end = start + word.len();
        let removed = |code: ErrorCode, found: String, write: &str| {
            Err(self.fatal(
                code,
                start,
                end,
                found,
                "it is not part of this language",
                Some(write.to_string()),
            ))
        };

        match word {
            "import" => Err(self.fatal(
                ErrorCode::Import,
                start,
                end,
                "an import",
                "an SDK program can reach only `macro`, `session`, `execution` and `module`",
                Some("put code that needs a library in the `module` argument and call it as `await module.render(data)`; SDK class names such as `Task` are already available as types".to_string()),
            )),
            "class" => Err(self.fatal(
                ErrorCode::Class,
                start,
                end,
                "a class",
                "classes bring `this`, prototypes and constructors, which the checker cannot follow",
                Some("use plain objects and functions".to_string()),
            )),
            "var" => removed(ErrorCode::Var, "a `var` declaration".to_string(), "`const`, or `let` when the value changes"),
            "switch" => removed(
                ErrorCode::Switch,
                "a `switch` statement".to_string(),
                "if (x === 'a') { … } else if (x === 'b') { … } else { … }",
            ),
            "do" => removed(ErrorCode::Do, "a `do`-`while` loop".to_string(), "`while`"),
            "with" | "debugger" => removed(ErrorCode::Syntax, format!("a `{word}` statement"), "remove it"),
            "export" => Err(self.fatal(
                ErrorCode::Export,
                start,
                end,
                "`export` inside a function",
                "only the top-level `main` is exported",
                Some("declare it without `export`".to_string()),
            )),
            word if TYPE_DECLARATION_WORDS.contains(&word) => {
                let after = i.get(word.len()..).unwrap_or("");
                let (after, ()) = self.ws(after)?;
                let names_something = self.peek_word(after).is_some() && !self.newline_before(self.offset(after));
                if names_something {
                    return removed(
                        ErrorCode::TypeDecl,
                        format!("{} `{word}` declaration", if word.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" }),
                        "inline the type where it is used: `(item: { id: string; done: boolean }) => …`",
                    );
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// `StatementListItem : Statement | Declaration`.
    pub(crate) fn statement_list_item(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        match self.peek_word(i) {
            Some("function") => {
                let (rest, function) = self.function_declaration(i)?;
                return Ok((
                    rest,
                    self.statement_node(StatementKind::Function(function), start, rest),
                ));
            }
            Some("async") if self.async_function_follows(i)? => {
                let (rest, function) = self.function_declaration(i)?;
                return Ok((
                    rest,
                    self.statement_node(StatementKind::Function(function), start, rest),
                ));
            }
            Some("let" | "const") => {
                let (rest, declaration) = self.lexical_declaration(i)?;
                return Ok((
                    rest,
                    self.statement_node(StatementKind::Lexical(declaration), start, rest),
                ));
            }
            _ => {}
        }
        self.statement(i)
    }

    /// A statement node from `start` to the end of the last token before `i`.
    fn statement_node(&self, kind: StatementKind, start: usize, i: &'a str) -> Statement {
        Statement {
            kind,
            span: self.span(start, self.end_of(i)),
        }
    }

    /// `Statement`, with the refusal productions.
    pub(crate) fn statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let _guard = self.enter(i)?;
        let start = self.offset(i);

        if self.at_punct(i, "{") {
            let (rest, block) = self.block(i)?;
            return Ok((
                rest,
                self.statement_node(StatementKind::Block(block), start, rest),
            ));
        }
        if self.at_punct(i, ";") {
            return self.empty_statement(i);
        }
        match self.peek_word(i) {
            Some("if") => return self.if_statement(i),
            Some("while" | "for") => return self.iteration_statement(i),
            Some("continue") => return self.continue_statement(i),
            Some("break") => return self.break_statement(i),
            Some("return") => return self.return_statement(i),
            Some("throw") => return self.throw_statement(i),
            Some("try") => return self.try_statement(i),
            Some(word @ ("function" | "let" | "const")) => {
                return self.refuse(
                    ErrorCode::Syntax,
                    start,
                    start + word.len(),
                    format!("a `{word}` declaration as the body of `if`, `else` or a loop"),
                    "a declaration is not a statement on its own",
                    Some("wrap it in braces: `{ … }`".to_string()),
                );
            }
            _ => {}
        }
        self.statement_refusal(i)?;

        // A label: `name:` at statement start.
        if let Some(word) = self.peek_word(i).filter(|w| !is_reserved(w)) {
            let after = i.get(word.len()..).unwrap_or("");
            let (after, ()) = self.ws(after)?;
            if self.at_punct(after, ":") {
                return self.removed(
                    ErrorCode::Label,
                    start,
                    self.offset(after) + 1,
                    format!("the label `{word}:`"),
                    "`if` and `break`",
                );
            }
        }

        self.expression_statement(i)
    }

    /// `Block : { StatementList opt }`.
    pub(crate) fn block(&self, i: &'a str) -> PResult<'a, Block> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "{")?;
        let mut statements = Vec::new();
        loop {
            if self.at_punct(rest, "}") {
                break;
            }
            if rest.is_empty() {
                return self.unexpected(rest, "`}`");
            }
            let (after, statement) = self.statement_list_item(rest)?;
            statements.push(statement);
            rest = after;
        }
        let (rest, _) = self.punctuator(rest, "}")?;
        let span = self.span(start, self.end_of(rest));
        Ok((rest, Block { statements, span }))
    }

    /// `EmptyStatement : ;`.
    pub(crate) fn empty_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.punctuator(i, ";")?;
        Ok((rest, self.statement_node(StatementKind::Empty, start, rest)))
    }

    /// The `;` that ends a statement (G1: never inserted). A missing one
    /// before a line break, `}` or the end is recorded and parsing goes on,
    /// so that every missing `;` is reported together.
    pub(crate) fn semicolon(&self, i: &'a str) -> PResult<'a, ()> {
        if self.at_punct(i, ";") {
            let (rest, _) = self.punctuator(i, ";")?;
            return Ok((rest, ()));
        }
        let at = self.offset(i);
        if self.newline_before(at) || self.at_punct(i, "}") || i.is_empty() {
            self.record_missing_semicolon(self.previous_end(at));
            return Ok((i, ()));
        }
        let (found, end) = self.describe_token(at);
        self.refuse(
            ErrorCode::Syntax,
            at,
            end,
            format!("{found} where the statement should end"),
            "a statement ends with `;`",
            Some("end the statement with `;`, or fix the expression before it".to_string()),
        )
    }

    /// `ExpressionStatement : Expression ;`.
    pub(crate) fn expression_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, expression) = self.expression(i)?;
        let (rest, ()) = self.semicolon(rest)?;
        Ok((
            rest,
            self.statement_node(StatementKind::Expression(expression), start, rest),
        ))
    }

    /// `( Expression )` after `if` / `while`.
    fn parenthesized_condition(&self, i: &'a str) -> PResult<'a, crate::ast::Expression> {
        let (rest, _) = self.punctuator(i, "(")?;
        let (rest, test) = self.expression(rest)?;
        if !self.at_punct(rest, ")") {
            return self.unexpected(rest, "`)`");
        }
        let (rest, _) = self.punctuator(rest, ")")?;
        Ok((rest, test))
    }

    /// `IfStatement : if ( Expression ) Statement else Statement | if ( Expression ) Statement`.
    pub(crate) fn if_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "if")?;
        let (rest, test) = cut(self.parenthesized_condition(rest))?;
        let (rest, consequent) = cut(self.statement(rest))?;
        let (rest, alternate) = if self.at_word(rest, "else") {
            let (rest, _) = self.keyword(rest, "else")?;
            let (rest, alternate) = cut(self.statement(rest))?;
            (rest, Some(Box::new(alternate)))
        } else {
            (rest, None)
        };
        let kind = StatementKind::If {
            test,
            consequent: Box::new(consequent),
            alternate,
        };
        Ok((rest, self.statement_node(kind, start, rest)))
    }

    /// `IterationStatement : while … | for …`.
    pub(crate) fn iteration_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        if self.at_word(i, "while") {
            return self.while_statement(i);
        }
        self.for_statement(i)
    }

    /// `while ( Expression ) Statement`.
    pub(crate) fn while_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "while")?;
        let (rest, test) = cut(self.parenthesized_condition(rest))?;
        let (rest, body) = cut(self.statement(rest))?;
        let kind = StatementKind::While {
            test,
            body: Box::new(body),
        };
        Ok((rest, self.statement_node(kind, start, rest)))
    }

    /// `for ( LexicalDeclaration Expression opt ; Expression opt ) Statement`,
    /// `for ( ForDeclaration of AssignmentExpression ) Statement` and
    /// `for await ( ForDeclaration of AssignmentExpression ) Statement`.
    pub(crate) fn for_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "for")?;
        let (rest, is_await) = if self.at_word(rest, "await") {
            let (rest, _) = self.keyword(rest, "await")?;
            (rest, true)
        } else {
            (rest, false)
        };
        let (rest, _) = cut(self.punctuator(rest, "("))?;
        let head = self.offset(rest);

        let kind = match self.peek_word(rest) {
            Some("var") => {
                return self.removed(
                    ErrorCode::Var,
                    head,
                    head + 3,
                    "a `var` declaration",
                    "`const`, or `let` when the value changes",
                );
            }
            Some(word @ ("let" | "const")) => {
                let kind = if word == "let" {
                    LetOrConst::Let
                } else {
                    LetOrConst::Const
                };
                let (after, _) = self.keyword(rest, if word == "let" { "let" } else { "const" })?;
                let binding_start = self.offset(after);
                let (after, target) = cut(self.binding_target(after))?;
                (after, kind, target, binding_start)
            }
            _ => {
                if self.at_punct(rest, ";") {
                    return self.refuse(
                        ErrorCode::Syntax,
                        head,
                        head + 1,
                        "a `for` loop without a declaration",
                        "a `for` loop declares its counter",
                        Some("for (let i = 0; i < n; i++) { … }, or `while (…)`".to_string()),
                    );
                }
                let (after, expression) = cut(self.expression(rest))?;
                if self.at_word(after, "of") || self.at_word(after, "in") {
                    let _ = expression;
                    return self.refuse(
                        ErrorCode::Syntax,
                        head,
                        self.end_of(after),
                        "a `for` loop over a variable declared elsewhere",
                        "the loop variable is declared in the loop",
                        Some("for (const item of items) { … }".to_string()),
                    );
                }
                return self.refuse(
                    ErrorCode::Syntax,
                    head,
                    self.end_of(after),
                    "a `for` loop that starts with an expression",
                    "a `for` loop declares its counter",
                    Some("for (let i = 0; i < n; i++) { … }".to_string()),
                );
            }
        };
        let (after_binding, declaration_kind, target, binding_start) = kind;

        if self.at_word(after_binding, "in") {
            let at = self.offset(after_binding);
            return self.removed(
                ErrorCode::ForIn,
                at,
                at + 2,
                "a `for`-`in` loop",
                "for (const [key, value] of Object.entries(obj)) { … }",
            );
        }
        if self.at_word(after_binding, "of") {
            let (after, _) = self.keyword(after_binding, "of")?;
            let (after, iterable) = cut(self.assignment_expression(after))?;
            let (after, _) = cut(self.punctuator(after, ")"))?;
            let (after, body) = cut(self.statement(after))?;
            let kind = StatementKind::ForOf {
                is_await,
                kind: declaration_kind,
                binding: target,
                iterable,
                body: Box::new(body),
            };
            return Ok((after, self.statement_node(kind, start, after)));
        }
        if is_await {
            return self.unexpected(
                after_binding,
                "`of` (`for await` loops are `for await (const x of …)`)",
            );
        }

        // The classic `for`: finish the `LexicalDeclaration`.
        let declaration_start = head;
        let (mut rest, first) =
            cut(self.lexical_binding_rest(after_binding, declaration_kind, target, binding_start))?;
        let mut bindings = vec![first];
        while self.at_punct(rest, ",") {
            let (after, _) = self.punctuator(rest, ",")?;
            let (after, binding) = cut(self.lexical_binding(after, declaration_kind))?;
            bindings.push(binding);
            rest = after;
        }
        let (rest, _) = cut(self.punctuator(rest, ";"))?;
        let init = LexicalDeclaration {
            kind: declaration_kind,
            bindings,
            span: self.span(declaration_start, self.end_of(rest)),
        };

        let (rest, test) = if self.at_punct(rest, ";") {
            (rest, None)
        } else {
            let (rest, test) = cut(self.expression(rest))?;
            (rest, Some(test))
        };
        let (rest, _) = cut(self.punctuator(rest, ";"))?;
        let (rest, update) = if self.at_punct(rest, ")") {
            (rest, None)
        } else {
            let (rest, update) = cut(self.expression(rest))?;
            (rest, Some(update))
        };
        let (rest, _) = cut(self.punctuator(rest, ")"))?;
        let (rest, body) = cut(self.statement(rest))?;
        let kind = StatementKind::For {
            init,
            test,
            update,
            body: Box::new(body),
        };
        Ok((rest, self.statement_node(kind, start, rest)))
    }

    /// A label after `break` / `continue` (E-LABEL), checked on one line.
    fn refuse_jump_label(&self, i: &'a str, keyword: &str) -> Result<(), nom::Err<super::PError>> {
        let at = self.offset(i);
        if let Some(word) = self.peek_word(i)
            && !self.newline_before(at)
            && !is_reserved(word)
        {
            return Err(self.fatal(
                ErrorCode::Label,
                at,
                at + word.len(),
                format!("`{keyword} {word}`, a jump to a label"),
                "it is not part of this language",
                Some("`if` and `break`".to_string()),
            ));
        }
        Ok(())
    }

    /// `ContinueStatement : continue ;`.
    pub(crate) fn continue_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "continue")?;
        self.refuse_jump_label(rest, "continue")?;
        let (rest, ()) = self.semicolon(rest)?;
        Ok((
            rest,
            self.statement_node(StatementKind::Continue, start, rest),
        ))
    }

    /// `BreakStatement : break ;`.
    pub(crate) fn break_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "break")?;
        self.refuse_jump_label(rest, "break")?;
        let (rest, ()) = self.semicolon(rest)?;
        Ok((rest, self.statement_node(StatementKind::Break, start, rest)))
    }

    /// `ReturnStatement : return ; | return [no LineTerminator here] Expression ;`.
    pub(crate) fn return_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "return")?;
        let at = self.offset(rest);
        let value_on_next_line = self.newline_before(at)
            && !self.at_punct(rest, ";")
            && !self.at_punct(rest, "}")
            && !rest.is_empty();
        if value_on_next_line {
            self.record_return_break(self.previous_end(at));
            return Ok((
                rest,
                self.statement_node(StatementKind::Return(None), start, rest),
            ));
        }
        if self.at_punct(rest, ";") || self.at_punct(rest, "}") || rest.is_empty() {
            let (rest, ()) = self.semicolon(rest)?;
            return Ok((
                rest,
                self.statement_node(StatementKind::Return(None), start, rest),
            ));
        }
        let (rest, argument) = cut(self.expression(rest))?;
        let (rest, ()) = self.semicolon(rest)?;
        Ok((
            rest,
            self.statement_node(StatementKind::Return(Some(argument)), start, rest),
        ))
    }

    /// `ThrowStatement : throw [no LineTerminator here] Expression ;`.
    pub(crate) fn throw_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "throw")?;
        if self.newline_before(self.offset(rest)) {
            return self.refuse(
                ErrorCode::LineBreak,
                start,
                start + 5,
                "a line break after `throw`",
                "the thrown value must start on the line of `throw`",
                Some("throw new Error('…');".to_string()),
            );
        }
        let (rest, argument) = cut(self.expression(rest))?;
        let (rest, ()) = self.semicolon(rest)?;
        Ok((
            rest,
            self.statement_node(StatementKind::Throw(argument), start, rest),
        ))
    }

    /// `TryStatement : try Block Catch | try Block Finally | try Block Catch Finally`.
    pub(crate) fn try_statement(&self, i: &'a str) -> PResult<'a, Statement> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "try")?;
        let (rest, block) = cut(self.block(rest))?;
        let (rest, handler) = if self.at_word(rest, "catch") {
            let (rest, handler) = self.catch(rest)?;
            (rest, Some(handler))
        } else {
            (rest, None)
        };
        let (rest, finalizer) = if self.at_word(rest, "finally") {
            let (rest, _) = self.keyword(rest, "finally")?;
            let (rest, finalizer) = cut(self.block(rest))?;
            (rest, Some(finalizer))
        } else {
            (rest, None)
        };
        if handler.is_none() && finalizer.is_none() {
            return self.unexpected(rest, "`catch` or `finally`");
        }
        let kind = StatementKind::Try {
            block,
            handler,
            finalizer,
        };
        Ok((rest, self.statement_node(kind, start, rest)))
    }

    /// `Catch : catch ( CatchParameter ) Block | catch Block`.
    pub(crate) fn catch(&self, i: &'a str) -> PResult<'a, CatchClause> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "catch")?;
        let (rest, param) = if self.at_punct(rest, "(") {
            let (rest, _) = self.punctuator(rest, "(")?;
            let (rest, param) = cut(self.catch_parameter(rest))?;
            let (rest, _) = cut(self.punctuator(rest, ")"))?;
            (rest, Some(param))
        } else {
            (rest, None)
        };
        let (rest, body) = cut(self.block(rest))?;
        let span = self.span(start, self.end_of(rest));
        Ok((rest, CatchClause { param, body, span }))
    }

    /// `CatchParameter : BindingIdentifier TypeAnnotation opt`.
    pub(crate) fn catch_parameter(&self, i: &'a str) -> PResult<'a, CatchParameter> {
        if self.at_punct(i, "{") || self.at_punct(i, "[") {
            let at = self.offset(i);
            return self.refuse(
                ErrorCode::Syntax,
                at,
                at + 1,
                "a destructured `catch` parameter",
                "what was thrown is not known, so it is not destructured",
                Some("catch (error) { … error.message … }".to_string()),
            );
        }
        let (rest, name) = self.binding_identifier(i)?;
        let (rest, type_annotation) = if self.at_punct(rest, ":") {
            let (rest, ty) = self.type_annotation(rest)?;
            (rest, Some(ty))
        } else {
            (rest, None)
        };
        Ok((
            rest,
            CatchParameter {
                name,
                type_annotation,
            },
        ))
    }

    /// `LexicalDeclaration : LetOrConst BindingList ;`.
    pub(crate) fn lexical_declaration(&self, i: &'a str) -> PResult<'a, LexicalDeclaration> {
        let start = self.offset(i);
        let (kind, word) = if self.at_word(i, "let") {
            (LetOrConst::Let, "let")
        } else {
            (LetOrConst::Const, "const")
        };
        let (rest, _) = self.keyword(i, word)?;
        if kind == LetOrConst::Const && self.at_word(rest, "enum") {
            return self.removed(
                ErrorCode::TypeDecl,
                start,
                self.offset(rest) + 4,
                "a `const enum` declaration",
                "inline the values as constants",
            );
        }
        let (mut rest, first) = cut(self.lexical_binding(rest, kind))?;
        let mut bindings = vec![first];
        while self.at_punct(rest, ",") {
            let (after, _) = self.punctuator(rest, ",")?;
            let (after, binding) = cut(self.lexical_binding(after, kind))?;
            bindings.push(binding);
            rest = after;
        }
        let (rest, ()) = self.semicolon(rest)?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            LexicalDeclaration {
                kind,
                bindings,
                span,
            },
        ))
    }

    /// `LexicalBinding : BindingIdentifier TypeAnnotation opt Initializer opt |
    /// BindingPattern TypeAnnotation opt Initializer`.
    pub(crate) fn lexical_binding(
        &self,
        i: &'a str,
        kind: LetOrConst,
    ) -> PResult<'a, LexicalBinding> {
        let start = self.offset(i);
        let (rest, target) = self.binding_target(i)?;
        self.lexical_binding_rest(rest, kind, target, start)
    }

    /// The rest of a `LexicalBinding` after its target.
    fn lexical_binding_rest(
        &self,
        i: &'a str,
        kind: LetOrConst,
        target: BindingTarget,
        start: usize,
    ) -> PResult<'a, LexicalBinding> {
        let (rest, type_annotation) = if self.at_punct(i, ":") {
            let (rest, ty) = self.type_annotation(i)?;
            (rest, Some(ty))
        } else {
            (i, None)
        };
        let (rest, init) = self.optional_initializer(rest)?;
        let is_pattern = !matches!(target, BindingTarget::Identifier(_));
        if init.is_none() && (kind == LetOrConst::Const || is_pattern) {
            let end = self.end_of(rest);
            let found = if is_pattern {
                "a destructuring declaration without `= value`"
            } else {
                "a `const` without a value"
            };
            return self.refuse(
                ErrorCode::Init,
                start,
                end,
                found,
                "a `const` is given its value where it is declared, and a pattern destructures a value",
                Some(format!("{} = …;", self.text(start, end))),
            );
        }
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            LexicalBinding {
                target,
                type_annotation,
                init,
                span,
            },
        ))
    }

    /// `FunctionDeclaration` and `AsyncFunctionDeclaration` (no generators,
    /// type parameters or overloads).
    pub(crate) fn function_declaration(&self, i: &'a str) -> PResult<'a, FunctionDeclaration> {
        let start = self.offset(i);
        let (rest, is_async) = if self.at_word(i, "async") {
            let (rest, _) = self.keyword(i, "async")?;
            (rest, true)
        } else {
            (i, false)
        };
        let (rest, _) = self.keyword(rest, "function")?;
        if self.at_punct(rest, "*") {
            let at = self.offset(rest);
            return self.removed(
                ErrorCode::Generator,
                start,
                at + 1,
                "a generator function `function*`",
                "a loop",
            );
        }
        if self.peek_word(rest).is_none() {
            return self.unexpected(rest, "the function's name");
        }
        let (rest, name) = cut(self.binding_identifier(rest))?;
        if rest.starts_with('<') {
            let at = self.offset(rest);
            return self.removed(
                ErrorCode::TypeArgs,
                at,
                at + 1,
                "type parameters `<T>` on a function",
                "drop `<…>` and name the types",
            );
        }
        let (rest, _) = cut(self.punctuator(rest, "("))?;
        let (rest, params) = cut(self.formal_parameters(rest))?;
        let (rest, _) = cut(self.punctuator(rest, ")"))?;
        let (rest, return_type) = if self.at_punct(rest, ":") {
            let (rest, ty) = self.type_annotation(rest)?;
            (rest, Some(ty))
        } else {
            (rest, None)
        };
        if !self.at_punct(rest, "{") {
            return self.refuse(
                ErrorCode::Syntax,
                start,
                self.end_of(rest),
                "a function declaration without a body",
                "a function is declared once, with its body (no overloads)",
                Some(format!("{} {{ … }}", self.text(start, self.end_of(rest)))),
            );
        }
        let (rest, body) = self.block(rest)?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            FunctionDeclaration {
                is_async,
                name,
                params,
                return_type,
                body,
                span,
            },
        ))
    }
}
