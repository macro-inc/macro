//! Functions: the module and `main` (K-CTX, K-RESULT), function declarations
//! and `const` arrows (K-FN, K-FN-FWD), callbacks' bodies (K-CALLBACK), and
//! `return`.

use super::Analyzer;
use super::call::CallbackArgs;
use super::expect::Expectation;
use super::expr::strip_parens;
use super::messages::describe;
use super::scope::{FnId, Slot};
use crate::ast::{
    ArrowBody, ArrowFunction, BindingProperty, BindingTarget, Expression, ExpressionKind,
    FormalParameter, FunctionDeclaration, Module, ModuleItem, PropertyDefinition, PropertyName,
    UnaryOperator,
};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::Kind;

/// The keys `main`'s result may have (K-RESULT).
const RESULT_KEYS: [&str; 3] = ["data", "reviews", "images"];

/// One parameter of a function, as callers see it.
#[derive(Clone, Debug)]
pub(super) struct ParamSig {
    /// The name, or the pattern's text.
    pub name: String,
    pub kind: Kind,
    pub annotated: bool,
    pub span: Span,
}

/// A function declared in the program (K-FN).
#[derive(Clone, Debug)]
pub(super) struct FunctionInfo {
    pub is_async: bool,
    pub params: Vec<ParamSig>,
    /// ⟦T⟧ of the declared result type, as written (`Promise<Task>`).
    pub declared_result: Option<Kind>,
    /// The result kind, once the body has been analyzed.
    pub result: Option<Kind>,
    /// A call used the "returns data" assumption before the body was analyzed (K-FN-FWD).
    pub forward_assumed: bool,
    pub name_span: Span,
}

/// The function whose body is being analyzed.
pub(super) struct Frame {
    pub is_async: bool,
    pub is_main: bool,
    /// ⟦T⟧ of the declared result type.
    pub declared: Option<Kind>,
    /// The join of the `return`s so far, one `Promise` removed for an async function.
    pub returns: Option<Kind>,
    pub returned: bool,
}

/// Where a function's parameter kinds come from.
pub(super) enum ParamSource<'a> {
    /// Annotations, data defaults, otherwise `Data` (K-FN).
    Declared,
    /// What a built-in passes to a callback (K-CALLBACK).
    Supplied {
        args: &'a CallbackArgs,
        method: &'a str,
    },
}

impl Analyzer<'_> {
    /// The whole program: top-level functions are hoisted, then items are
    /// analyzed in text order.
    pub(super) fn module(&mut self, module: &Module) {
        self.prescan_module(module);
        self.scopes.push();

        for item in &module.items {
            match item {
                ModuleItem::Function(function) | ModuleItem::Export { function, .. } => {
                    self.register_function(function);
                }
                ModuleItem::Lexical(_) => {}
            }
        }

        for item in &module.items {
            match item {
                ModuleItem::Function(function) => self.function_declaration(function, false),
                ModuleItem::Export { function, .. } => self.function_declaration(function, true),
                ModuleItem::Lexical(declaration) => self.lexical(declaration),
            }
        }

        self.scopes.pop();
    }

    /// Collects a function's signature and binds its name (on entering its scope).
    pub(super) fn register_function(&mut self, function: &FunctionDeclaration) -> FnId {
        let params = self.param_sigs(&function.params);
        let declared_result = function
            .return_type
            .as_ref()
            .map(|annotation| self.annotation(annotation).unwrap_or(Kind::Data));

        let id = self.functions.len();
        self.functions.push(FunctionInfo {
            is_async: function.is_async,
            params,
            declared_result,
            result: None,
            forward_assumed: false,
            name_span: function.name.span,
        });
        self.scopes.declare(
            &function.name.name,
            function.name.span,
            false,
            Slot::Function(id),
        );
        id
    }

    /// K-FN: parameter kinds from annotations, data defaults, otherwise `Data`.
    fn param_sigs(&mut self, params: &[FormalParameter]) -> Vec<ParamSig> {
        params
            .iter()
            .map(|param| {
                let annotated = param.type_annotation.is_some();
                let kind = match &param.type_annotation {
                    Some(annotation) => self.annotation(annotation).unwrap_or(Kind::Data),
                    None => param.init.as_ref().map_or(Kind::Data, literal_kind),
                };
                ParamSig {
                    name: self.param_name(param),
                    kind,
                    annotated,
                    span: param.span,
                }
            })
            .collect()
    }

    fn param_name(&self, param: &FormalParameter) -> String {
        match &param.target {
            BindingTarget::Identifier(ident) => ident.name.clone(),
            _ => self.text(param.span),
        }
    }

    /// A function declaration, analyzed where it is written.
    pub(super) fn function_declaration(&mut self, function: &FunctionDeclaration, is_main: bool) {
        let Some(id) = self.function_id(&function.name.name) else {
            return;
        };

        let Some(info) = self.functions.get(id) else {
            return;
        };
        let params = info.params.clone();
        let declared = info.declared_result.clone();

        self.frames.push(Frame {
            is_async: function.is_async,
            is_main,
            declared: declared.clone(),
            returns: None,
            returned: false,
        });
        self.scopes.push();

        if is_main {
            self.context_parameter(&function.params);
        } else {
            let kinds: Vec<Kind> = params.iter().map(|param| param.kind.clone()).collect();
            self.bind_params(&function.params, &kinds);
        }

        self.block_statements(&function.body.statements);

        self.scopes.pop();
        let frame = self.frames.pop();

        if is_main && !frame.as_ref().is_some_and(|frame| frame.returned) {
            self.error(
                ErrorCode::Result,
                function.name.span,
                "`main` without a `return`",
                "main returns `{ data, reviews?, images? }`",
                Some("return { data: { … } };".to_string()),
            );
        }

        self.finish_function(id, frame);
    }

    /// The function a name in scope refers to.
    fn function_id(&self, name: &str) -> Option<FnId> {
        let id = self.scopes.resolve(name)?;
        match self.scopes.get(id)?.slot {
            Slot::Function(function) => Some(function),
            _ => None,
        }
    }

    /// Records a function's result kind and checks K-FN-FWD's assumption.
    fn finish_function(&mut self, id: FnId, frame: Option<Frame>) {
        let Some(frame) = frame else {
            return;
        };
        let Some(info) = self.functions.get(id) else {
            return;
        };

        let body = frame.returns.unwrap_or(Kind::Nil).stored();
        let result = match (&info.declared_result, info.is_async) {
            (Some(declared), true) => Kind::promise(declared.awaited()),
            (Some(declared), false) => declared.clone(),
            (None, true) => Kind::promise(body.clone()),
            (None, false) => body.clone(),
        };

        let assumption_failed =
            info.forward_assumed && info.declared_result.is_none() && !body.is_data_like();
        let name_span = info.name_span;

        if let Some(info) = self.functions.get_mut(id) {
            info.result = Some(result);
        }

        if assumption_failed {
            let name = self.text(name_span);
            self.error(
                ErrorCode::ReturnType,
                name_span,
                format!("`{name}` is called before its body is checked (or calls itself) and returns {}", describe(&body)),
                "a call before the checker reaches the body assumes it returns plain data",
                Some(format!(
                    "declare it with `function` and a result type: `async function {name}(…): Promise<{}> {{ … }}`",
                    super::expect::type_text(&body)
                )),
            );
        }
    }

    /// K-CTX: `main({ macro, session, execution, module }: CodeContext)`.
    fn context_parameter(&mut self, params: &[FormalParameter]) {
        let Some(FormalParameter {
            target: BindingTarget::Object(pattern),
            ..
        }) = params.first()
        else {
            return;
        };

        for property in &pattern.properties {
            let BindingProperty::Single { name, .. } = property else {
                continue;
            };

            match name.name.as_str() {
                "module" => {
                    self.scopes
                        .declare("module", name.span, false, Slot::Module);
                }
                context => match self.table.context(context) {
                    Some(kind) => {
                        self.scopes.declare(
                            context,
                            name.span,
                            false,
                            Slot::Value {
                                kind,
                                decided: None,
                            },
                        );
                    }
                    None => {
                        self.scopes
                            .declare(context, name.span, false, Slot::Poisoned);
                        self.error(
                            ErrorCode::Context,
                            name.span,
                            format!("`{context}` in main's parameter"),
                            "main receives only `macro`, `session`, `execution` and `module`, those this run has; the SDK is already authenticated",
                            Some("export async function main({ macro }: CodeContext)".to_string()),
                        );
                    }
                },
            }
        }
    }

    /// Binds parameters to their kinds; a default must fit (K-FN).
    fn bind_params(&mut self, params: &[FormalParameter], kinds: &[Kind]) {
        for (param, kind) in params.iter().zip(kinds) {
            if let Some(init) = &param.init {
                let parameter = self.param_name(param);
                self.expect(init, kind, &Expectation::Default { parameter });
            }

            self.binding_parameters = true;
            self.destructure(&param.target, Some(kind.clone()), param.span, false);
            self.binding_parameters = false;
        }
    }

    /// An arrow function's body (K-FN for a `const` arrow, K-CALLBACK for a
    /// callback, K-NOFN's fallback). Returns its result kind.
    pub(super) fn arrow(
        &mut self,
        arrow: &ArrowFunction,
        span: Span,
        source: ParamSource<'_>,
        function: Option<FnId>,
    ) -> Option<Kind> {
        let kinds = match &source {
            ParamSource::Declared => match function.and_then(|id| self.functions.get(id)) {
                Some(info) => info.params.iter().map(|param| param.kind.clone()).collect(),
                None => self
                    .param_sigs(&arrow.params)
                    .into_iter()
                    .map(|param| param.kind)
                    .collect(),
            },
            ParamSource::Supplied { args, method } => self.callback_params(arrow, args, method)?,
        };

        self.frames.push(Frame {
            is_async: arrow.is_async,
            is_main: false,
            declared: None,
            returns: None,
            returned: false,
        });
        self.scopes.push();
        self.bind_params(&arrow.params, &kinds);

        let mut ok = true;
        match &arrow.body {
            ArrowBody::Expression(expression) => {
                ok = self.return_value(Some(expression), expression.span);
            }
            ArrowBody::Block(block) => self.block_statements(&block.statements),
        }

        self.scopes.pop();
        let frame = self.frames.pop()?;
        let _ = span;

        let body = frame.returns.clone().unwrap_or(Kind::Nil).stored();
        let result = if arrow.is_async {
            Kind::promise(body)
        } else {
            body
        };

        if let Some(id) = function {
            self.finish_function(id, Some(frame));
        }

        ok.then_some(result)
    }

    /// K-CALLBACK: an inline arrow's parameters take the supplied kinds; an
    /// annotated one must accept what is supplied and takes its annotation.
    fn callback_params(
        &mut self,
        arrow: &ArrowFunction,
        args: &CallbackArgs,
        method: &str,
    ) -> Option<Vec<Kind>> {
        let mut kinds = Vec::with_capacity(arrow.params.len());
        let mut ok = true;

        for (position, param) in arrow.params.iter().enumerate() {
            let supplied = args
                .supplied
                .get(position)
                .cloned()
                .unwrap_or_else(|| args.rest.clone());

            let kind = match &param.type_annotation {
                Some(annotation) => {
                    let annotated = self.annotation(annotation).unwrap_or(Kind::Data);
                    if !supplied.fits(&annotated) {
                        let at = Expression {
                            kind: ExpressionKind::Null,
                            span: param.span,
                        };
                        self.misfit(
                            &at,
                            &supplied,
                            &annotated,
                            &Expectation::Callback {
                                method: method.to_string(),
                                parameter: self.param_name(param),
                                position,
                            },
                        );
                        ok = false;
                    }
                    annotated
                }
                None => match &param.init {
                    // A default replaces `undefined`, so the parameter holds either.
                    Some(init) => supplied
                        .join(&literal_kind(init))
                        .unwrap_or(supplied)
                        .stored(),
                    None => supplied.stored(),
                },
            };

            kinds.push(kind);
        }

        ok.then_some(kinds)
    }

    /// `return e;` (and an arrow's expression body). Returns whether it was accepted.
    pub(super) fn return_value(&mut self, argument: Option<&Expression>, span: Span) -> bool {
        let Some(frame) = self.frames.last() else {
            return false;
        };
        let is_main = frame.is_main;
        let is_async = frame.is_async;
        let declared = frame.declared.clone();

        if let Some(frame) = self.frames.last_mut() {
            frame.returned = true;
        }

        if is_main {
            return self.main_result(argument, span);
        }

        if let Some(declared) = declared {
            let inner = if is_async {
                declared.awaited()
            } else {
                declared
            };
            let Some(expression) = argument else {
                return true;
            };

            let literal = matches!(
                strip_parens(expression).kind,
                ExpressionKind::Array(_) | ExpressionKind::Object(_)
            );
            if !is_async || literal {
                return self.expect(expression, &inner, &Expectation::Returned);
            }

            let Some(kind) = self.value(expression) else {
                return false;
            };
            let kind = kind.awaited();
            if kind.fits(&inner) {
                return true;
            }
            self.misfit(expression, &kind, &inner, &Expectation::Returned);
            return false;
        }

        let kind = match argument {
            Some(expression) => match self.value(expression) {
                Some(kind) => kind,
                None => return false,
            },
            None => Kind::Nil,
        };
        let kind = if is_async { kind.awaited() } else { kind };

        let previous = self.frames.last().and_then(|frame| frame.returns.clone());
        let joined = match previous {
            None => Some(kind.clone()),
            Some(previous) => previous.join(&kind).or_else(|| {
                self.error(
                    ErrorCode::Mixed,
                    argument.map_or(span, |expression| expression.span),
                    format!(
                        "a function that returns {} here and {} elsewhere",
                        describe(&kind),
                        describe(&previous)
                    ),
                    "a value is an SDK object or plain data, never either",
                    Some("return `null` for \"nothing\", or split the function in two".to_string()),
                );
                None
            }),
        };

        let Some(joined) = joined else {
            return false;
        };

        if let Some(frame) = self.frames.last_mut() {
            frame.returns = Some(joined);
        }
        true
    }

    /// K-RESULT: `return { data, reviews?, images? }` in `main`.
    fn main_result(&mut self, argument: Option<&Expression>, span: Span) -> bool {
        let shape_error = |analyzer: &mut Self, at: Span, found: String| {
            analyzer.error(
                ErrorCode::Result,
                at,
                found,
                "main returns `{ data, reviews?, images? }`",
                Some("return { data: { … } };".to_string()),
            );
        };

        let Some(expression) = argument else {
            shape_error(self, span, "`return;` in main".to_string());
            return false;
        };

        let ExpressionKind::Object(properties) = &strip_parens(expression).kind else {
            let found = match self.value(expression) {
                Some(kind) => format!("{} returned from main", describe(&kind)),
                None => return false,
            };
            shape_error(self, expression.span, found);
            return false;
        };

        let mut ok = true;
        let mut has_data = false;

        for property in properties {
            let (key, key_span, value) = match property {
                PropertyDefinition::Shorthand(ident) => (
                    ident.name.clone(),
                    ident.span,
                    Expression {
                        kind: ExpressionKind::Identifier(ident.clone()),
                        span: ident.span,
                    },
                ),
                PropertyDefinition::Property {
                    key: PropertyName::Literal(name),
                    value,
                    ..
                } => (
                    super::annot::property_name(name),
                    name.span(),
                    value.clone(),
                ),
                PropertyDefinition::Property { span, .. }
                | PropertyDefinition::Spread { span, .. } => {
                    let text = self.text(*span);
                    shape_error(self, *span, format!("`{text}` in main's result"));
                    ok = false;
                    continue;
                }
            };

            match key.as_str() {
                "data" | "reviews" => {
                    has_data |= key == "data";
                    ok &= self.result_data(&key, &value);
                }
                "images" => ok &= self.result_images(&value),
                _ => {
                    self.expr(&value);
                    shape_error(self, key_span, format!("`{key}` in main's result"));
                    ok = false;
                }
            }
        }

        if !has_data {
            shape_error(
                self,
                expression.span,
                "main's result without `data`".to_string(),
            );
            ok = false;
        }

        let _ = RESULT_KEYS;
        ok
    }

    /// `data` and `reviews` are plain data.
    fn result_data(&mut self, key: &str, value: &Expression) -> bool {
        let Some(kind) = self.value(value) else {
            return false;
        };

        if kind.is_data_like() {
            return true;
        }

        let text = self.text(value.span);
        let (why, write) = match (&kind, key) {
            (_, "reviews") => (
                "`reviews` holds `await review.reference()` values, which are data".to_string(),
                "reviews: [await review.reference()]".to_string(),
            ),
            (Kind::Obj(_), _) => (
                "`data` is plain JSON for you to read; an SDK object is not".to_string(),
                format!(
                    "return {{ data: {{ id: {text}.id, name: await {text}.name(), url: {text}.webUrl() }} }};"
                ),
            ),
            (Kind::Promise(_), _) => (
                "`data` is plain JSON for you to read; a promise is not".to_string(),
                format!("return {{ data: await {text} }};"),
            ),
            _ => (
                "`data` is plain JSON for you to read; SDK objects are not".to_string(),
                "return the ids and fields you need".to_string(),
            ),
        };

        self.error(
            ErrorCode::Result,
            value.span,
            format!("{} in `{key}`", describe(&kind)),
            why,
            Some(write),
        );
        false
    }

    /// `images`: a list or tuple of SDK image objects.
    fn result_images(&mut self, value: &Expression) -> bool {
        let Some(kind) = self.value(value) else {
            return false;
        };

        let receivers_ok = |kind: &Kind, table: &crate::table::TableView<'_>| match kind {
            Kind::Obj(receivers) => receivers.iter().all(|receiver| table.is_image(receiver)),
            Kind::Nil => true,
            _ => false,
        };

        let ok = match &kind {
            Kind::Nil | Kind::Empty => true,
            Kind::List(element) => receivers_ok(element, &self.table),
            Kind::Tuple(positions) => positions
                .iter()
                .all(|position| receivers_ok(position, &self.table)),
            _ => false,
        };

        if !ok {
            self.error(
                ErrorCode::Result,
                value.span,
                format!("`images` holding {}", describe(&kind)),
                "`images` holds the images SDK methods return, such as `await canvas.render()`",
                Some("images: [await canvas.render()]".to_string()),
            );
        }
        ok
    }
}

/// The kind of a parameter default as written: a literal's kind, else `Data`
/// (the default is checked against it when the body is analyzed).
pub(super) fn literal_kind(init: &Expression) -> Kind {
    match &strip_parens(init).kind {
        ExpressionKind::Number(_) => Kind::Num,
        ExpressionKind::Unary {
            operator: UnaryOperator::Minus | UnaryOperator::Plus,
            argument,
        } if matches!(strip_parens(argument).kind, ExpressionKind::Number(_)) => Kind::Num,
        ExpressionKind::Null => Kind::Nil,
        ExpressionKind::Identifier(ident) if ident.name == "undefined" => Kind::Nil,
        // A parameter is stored: an empty array default is data (Kind::stored).
        _ => Kind::Data,
    }
}
