//! Expressions: names (K-NAME, K-PENDING), literals (K-LIT, K-TEMPLATE,
//! K-ARRAY, K-OBJECT, K-NOFN), member access (K-SDKPROP, K-MEMBER, K-RAW,
//! K-INDEX), operators (K-OP, K-EQ, K-LOGIC), `await` (K-AWAIT) and casts
//! (K-AS).

use std::collections::BTreeMap;

use super::Analyzer;
use super::annot::property_name;
use super::messages::describe;
use super::scope::{BindingId, Decision, Slot};
use crate::ast::{
    ArrayElement, AsTarget, BinaryOperator, Expression, ExpressionKind, Ident, PropertyDefinition,
    PropertyName, TemplateLiteral, UnaryOperator,
};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::Kind;

/// The expression inside any parentheses.
pub(super) fn strip_parens(expression: &Expression) -> &Expression {
    let mut current = expression;
    while let ExpressionKind::Paren(inner) = &current.kind {
        current = inner;
    }
    current
}

impl Analyzer<'_> {
    /// The kind of an expression, `Raw` included. `None` means an error was
    /// reported inside it.
    pub(super) fn expr(&mut self, expression: &Expression) -> Option<Kind> {
        let kind = self.expression_kind(expression);
        if kind.is_none() {
            self.failed = true;
        }
        kind
    }

    fn expression_kind(&mut self, expression: &Expression) -> Option<Kind> {
        match &expression.kind {
            ExpressionKind::Paren(inner) => self.expr(inner),
            ExpressionKind::Identifier(ident) => self.name(ident),
            // K-LIT
            ExpressionKind::Null => Some(Kind::Nil),
            ExpressionKind::Number(_) => Some(Kind::Num),
            ExpressionKind::Boolean(_)
            | ExpressionKind::String(_)
            | ExpressionKind::Regex { .. } => Some(Kind::Data),
            ExpressionKind::Template(template) => self.template(template),
            ExpressionKind::Array(elements) => self.array(elements, expression.span),
            ExpressionKind::Object(properties) => self.object(properties),
            ExpressionKind::Arrow(arrow) => {
                // K-NOFN: an arrow anywhere but a `const` initializer or a callback.
                self.misplaced_arrow(arrow, expression.span, None);
                None
            }
            ExpressionKind::Member {
                object,
                property,
                optional: _,
            } => self.member(object, property),
            ExpressionKind::Index {
                object,
                index,
                optional: _,
            } => self.index(expression, object, index),
            ExpressionKind::Call { callee, arguments } => self.call(expression, callee, arguments),
            ExpressionKind::NonNull(inner) => self.expr(inner),
            ExpressionKind::New {
                callee,
                type_arguments: _,
                arguments,
            } => self.new_builtin(callee, arguments),
            ExpressionKind::Unary { operator, argument } => self.unary(*operator, argument),
            ExpressionKind::Await(argument) => self.await_expression(argument),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.binary(expression, *operator, left, right),
            ExpressionKind::InstanceOf { left, right: _ } => self.instance_of(left),
            ExpressionKind::As {
                expression: inner,
                target,
            } => self.cast(inner, target),
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => self.conditional(expression, test, consequent, alternate),
            ExpressionKind::Assign { .. } | ExpressionKind::Update { .. } => {
                // G3: the parser accepts these only as whole statements.
                self.error(
                    ErrorCode::Assign,
                    expression.span,
                    format!("`{}` inside an expression", self.text(expression.span)),
                    "an assignment is a statement of its own",
                    Some("write the assignment as its own statement".to_string()),
                );
                None
            }
        }
    }

    /// The kind of an expression used as a value: `Raw` is E-RAW (K-RAW).
    pub(super) fn value(&mut self, expression: &Expression) -> Option<Kind> {
        let kind = self.expr(expression)?;

        if kind == Kind::Raw {
            self.raw_error(expression);
            return None;
        }

        Some(kind)
    }

    /// K-NAME: a name used as a value. A pending binding is fixed to `Data`
    /// (K-PENDING's "any other occurrence").
    fn name(&mut self, ident: &Ident) -> Option<Kind> {
        let Some(id) = self.scopes.resolve(&ident.name) else {
            return self.builtin_value(ident);
        };

        let binding = self.scopes.get(id)?.clone();

        match binding.slot {
            Slot::Value { kind, .. } => Some(kind),
            Slot::Pending { .. } => {
                self.fix_pending(
                    id,
                    Kind::Data,
                    ident.span,
                    "where it was used as plain data".to_string(),
                );
                Some(Kind::Data)
            }
            Slot::Poisoned => None,
            Slot::Function(_) => {
                self.error(
                    ErrorCode::NotValue,
                    ident.span,
                    format!("`{}`, a function, used as a value", ident.name),
                    "functions can be called by name or given to built-in methods (`map`, `filter`, `then`, …), not stored or passed on",
                    Some(format!("call it: `{}(…)`", ident.name)),
                );
                None
            }
            Slot::Module => {
                self.error(
                    ErrorCode::NotValue,
                    ident.span,
                    "`module` used as a value",
                    "the module is reached only by calling its functions",
                    Some("await module.render(data)".to_string()),
                );
                None
            }
        }
    }

    /// The pending binding an expression names, without fixing it.
    pub(super) fn pending_binding(&self, expression: &Expression) -> Option<(BindingId, Kind)> {
        let ExpressionKind::Identifier(ident) = &strip_parens(expression).kind else {
            return None;
        };

        let id = self.scopes.resolve(&ident.name)?;
        match &self.scopes.get(id)?.slot {
            Slot::Pending { start } => Some((id, start.clone())),
            _ => None,
        }
    }

    /// K-PENDING: an occurrence that leaves a pending binding pending
    /// (`x.length`, an equality operand, `typeof x`, `!x`) reads its start kind.
    pub(super) fn non_fixing(&mut self, expression: &Expression) -> Option<Kind> {
        match self.pending_binding(expression) {
            Some((_, start)) => Some(start),
            None => self.expr(expression),
        }
    }

    /// K-PENDING: fixes a pending binding to a kind, once.
    pub(super) fn fix_pending(&mut self, id: BindingId, kind: Kind, at: Span, how: String) {
        let slot = match kind {
            // Still nothing said: `x = null` keeps it pending; `x = []` makes it an empty start.
            Kind::Nil | Kind::Empty => Slot::Pending { start: kind },
            kind => Slot::Value {
                kind,
                decided: Some(Decision { at, how }),
            },
        };
        self.scopes.set_slot(id, slot);
    }

    /// K-TEMPLATE: every substitution is data-like or `Raw`.
    fn template(&mut self, template: &TemplateLiteral) -> Option<Kind> {
        let mut ok = true;

        for substitution in &template.expressions {
            match self.expr(substitution) {
                Some(kind) if kind.is_data_like() || kind == Kind::Raw => {}
                Some(kind) => {
                    ok = false;
                    self.not_data(
                        substitution,
                        &kind,
                        "a template",
                        "a template turns its values into text",
                    );
                }
                None => ok = false,
            }
        }

        ok.then_some(Kind::Data)
    }

    /// E-NOTDATA: a non-data value where only data may go.
    pub(super) fn not_data(
        &mut self,
        expression: &Expression,
        kind: &Kind,
        place: &str,
        why: &str,
    ) {
        let text = self.text(expression.span);
        let write = match kind {
            Kind::Obj(_) => {
                format!("use the data you need, such as `{text}.id` or `await {text}.name()`")
            }
            Kind::Promise(_) => format!("await it first: `await {text}`"),
            Kind::Unknown => format!("`{text} instanceof Error ? {text}.message : String({text})`"),
            _ => "pass plain data".to_string(),
        };
        self.error(
            ErrorCode::NotData,
            expression.span,
            format!("{} in {place}", describe(kind)),
            why.to_string(),
            Some(write),
        );
    }

    /// A value that may be stored in an array or object literal (K-ARRAY,
    /// K-OBJECT): data-like, `Obj`, `List`, `Tuple`, `Record` or `Promise`.
    pub(super) fn element(&mut self, expression: &Expression, place: &str) -> Option<Kind> {
        if let ExpressionKind::Arrow(arrow) = &strip_parens(expression).kind {
            self.misplaced_arrow(arrow, expression.span, Some(place));
            return None;
        }

        let kind = self.value(expression)?;

        match kind {
            Kind::Unknown | Kind::Stream(_) | Kind::Opaque | Kind::Raw => {
                let text = self.text(expression.span);
                self.error(
                    ErrorCode::Kind,
                    expression.span,
                    format!("{} stored in {place}", describe(&kind)),
                    "arrays and objects hold plain data, SDK objects, lists of them and promises",
                    Some(match kind {
                        Kind::Unknown => format!("store `String({text})` or `{text}.message`"),
                        Kind::Stream(_) => {
                            format!("loop over it with `for await (const item of {text})`")
                        }
                        _ => "pass it straight to the SDK call that needs it".to_string(),
                    }),
                );
                None
            }
            kind => Some(kind),
        }
    }

    /// K-ARRAY.
    fn array(&mut self, elements: &[ArrayElement], whole: Span) -> Option<Kind> {
        let mut kinds: Vec<Kind> = Vec::with_capacity(elements.len());
        let mut has_spread = false;
        let mut ok = true;

        for element in elements {
            match element {
                ArrayElement::Expression(expression) => {
                    match self.element(expression, "an array") {
                        Some(kind) => kinds.push(kind),
                        None => ok = false,
                    }
                }
                ArrayElement::Spread { argument, .. } => {
                    has_spread = true;
                    match self.spread_elements(argument) {
                        Some(contributed) => kinds.extend(contributed),
                        None => ok = false,
                    }
                }
            }
        }

        if !ok {
            return None;
        }

        if elements.is_empty() {
            return Some(Kind::Empty);
        }

        if kinds.iter().all(Kind::is_data_like) {
            return Some(Kind::Data);
        }

        let all_equal = kinds.windows(2).all(|pair| pair.first() == pair.get(1));
        if !has_spread && !all_equal {
            return Some(Kind::tuple(kinds));
        }

        let mut joined = Kind::Nil;
        for kind in &kinds {
            match joined.join(kind) {
                Some(join) => joined = join,
                None => {
                    self.mixed_elements(elements, whole, &joined, kind);
                    return None;
                }
            }
        }

        Some(Kind::list(joined))
    }

    fn mixed_elements(
        &mut self,
        elements: &[ArrayElement],
        whole: Span,
        left: &Kind,
        right: &Kind,
    ) {
        let span = elements
            .iter()
            .map(|element| match element {
                ArrayElement::Expression(expression) => expression.span,
                ArrayElement::Spread { span, .. } => *span,
            })
            .reduce(|first, last| Span {
                end: last.end,
                ..first
            })
            .unwrap_or(whole);

        self.error(
            ErrorCode::Mixed,
            span,
            format!(
                "an array holding {} and {}",
                describe(left),
                describe(right)
            ),
            "an array holds SDK objects or plain data, not both",
            Some("keep SDK objects and plain data in separate arrays".to_string()),
        );
    }

    /// The element kinds a spread in an array literal contributes (K-ARRAY, K-NOSPREAD).
    pub(super) fn spread_elements(&mut self, argument: &Expression) -> Option<Vec<Kind>> {
        let kind = self.value(argument)?;

        match kind {
            Kind::Nil | Kind::Empty => Some(Vec::new()),
            Kind::Data | Kind::Num => Some(vec![Kind::Data]),
            Kind::List(element) => Some(vec![element.as_ref().clone()]),
            Kind::Tuple(positions) => Some(positions.to_vec()),
            other => {
                self.spread_error(argument, &other);
                None
            }
        }
    }

    /// K-NOSPREAD: `...` on an SDK object, a caught value, an opaque value, a promise or a stream.
    pub(super) fn spread_error(&mut self, argument: &Expression, kind: &Kind) {
        let text = self.text(argument.span);
        let write = match kind {
            Kind::Obj(_) => {
                format!("name what you need: `{{ id: {text}.id, name: await {text}.name() }}`")
            }
            Kind::Promise(_) => format!("await it first: `...(await {text})`"),
            Kind::Stream(_) => format!("collect it with `for await (const item of {text})`"),
            _ => "name the fields you need".to_string(),
        };
        self.error(
            ErrorCode::Spread,
            argument.span,
            format!("`...` on {}", describe(kind)),
            match kind {
                Kind::Obj(_) => "spreading an SDK object copies its internals, not its fields",
                _ => "only plain data, lists and objects of data can be spread",
            },
            Some(write),
        );
    }

    /// K-OBJECT.
    fn object(&mut self, properties: &[PropertyDefinition]) -> Option<Kind> {
        let mut fields: BTreeMap<String, Kind> = BTreeMap::new();
        let mut ok = true;

        for property in properties {
            match property {
                PropertyDefinition::Shorthand(ident) => {
                    let expression = Expression {
                        kind: ExpressionKind::Identifier(ident.clone()),
                        span: ident.span,
                    };
                    match self.element(&expression, "an object") {
                        Some(kind) => {
                            fields.insert(ident.name.clone(), kind);
                        }
                        None => ok = false,
                    }
                }
                PropertyDefinition::Property { key, value, span } => match key {
                    PropertyName::Literal(name) => match self.element(value, "an object") {
                        Some(kind) => {
                            fields.insert(property_name(name), kind);
                        }
                        None => ok = false,
                    },
                    PropertyName::Computed { expression, .. } => {
                        if let ExpressionKind::String(key) = &strip_parens(expression).kind
                            && self.banned_key(&key.to_string_lossy(), expression.span)
                        {
                            ok = false;
                            continue;
                        }
                        // A computed key and its value are both data-like; the key
                        // could replace any field written before it.
                        ok &= self.data_like(expression, "a computed key");
                        ok &= self.data_like(value, "an object under a computed key");
                        ok &= self.no_overwritten_fields(&fields, None, *span);
                    }
                },
                PropertyDefinition::Spread { argument, span } => match self.value(argument) {
                    Some(Kind::Nil | Kind::Empty | Kind::Data | Kind::Num) => {
                        ok &= self.no_overwritten_fields(&fields, None, *span);
                    }
                    Some(Kind::Record(source)) => {
                        ok &= self.no_overwritten_fields(&fields, Some(&source), *span);
                        for (name, kind) in source.iter() {
                            fields.insert(name.clone(), kind.clone());
                        }
                    }
                    Some(other) => {
                        self.spread_error(argument, &other);
                        ok = false;
                    }
                    None => ok = false,
                },
            }
        }

        ok.then(|| Kind::record(fields))
    }

    /// A spread or computed key written after non-data fields could replace
    /// them with data; refused unless the spread source lists each of them.
    fn no_overwritten_fields(
        &mut self,
        fields: &BTreeMap<String, Kind>,
        source: Option<&BTreeMap<String, Kind>>,
        span: Span,
    ) -> bool {
        let replaced: Vec<&String> = fields
            .iter()
            .filter(|(name, kind)| {
                !kind.is_data_like() && !source.is_some_and(|source| source.contains_key(*name))
            })
            .map(|(name, _)| name)
            .collect();

        let Some(first) = replaced.first() else {
            return true;
        };

        let text = self.text(span);
        self.error(
            ErrorCode::Mixed,
            span,
            format!("`{text}` after `{first}`, which holds an SDK object"),
            "plain data written here could replace that field, and a field holds SDK objects or plain data, never either",
            Some(format!("write `{text}` before `{first}`")),
        );
        false
    }

    /// Requires a data-like value (E-NOTDATA), or reports E-RAW for `Raw`.
    pub(super) fn data_like(&mut self, expression: &Expression, place: &str) -> bool {
        match self.value(expression) {
            Some(kind) if kind.is_data_like() => true,
            Some(kind) => {
                self.not_data(expression, &kind, place, "only plain data can go there");
                false
            }
            None => false,
        }
    }

    /// K-OP (unary `+`, `-`) and K-EQ (`typeof`, `!`).
    fn unary(&mut self, operator: UnaryOperator, argument: &Expression) -> Option<Kind> {
        match operator {
            UnaryOperator::Typeof | UnaryOperator::Not => {
                self.any_value(argument)?;
                Some(Kind::Data)
            }
            UnaryOperator::Plus | UnaryOperator::Minus => {
                self.operand(argument, operator.as_str())?;
                Some(Kind::Num)
            }
        }
    }

    /// Any value kind, `Raw` included, leaving a pending binding pending.
    fn any_value(&mut self, expression: &Expression) -> Option<Kind> {
        self.non_fixing(expression)
    }

    /// An arithmetic or comparison operand (K-OP): data-like or `Raw`.
    fn operand(&mut self, expression: &Expression, operator: &str) -> Option<Kind> {
        let kind = self.expr(expression)?;

        if kind.is_data_like() || kind == Kind::Raw {
            return Some(kind);
        }

        self.not_data(
            expression,
            &kind,
            &format!("an operand of `{operator}`"),
            "operators work on plain data; on an SDK object they would call its methods",
        );
        None
    }

    /// K-OP, K-EQ and K-LOGIC.
    fn binary(
        &mut self,
        whole: &Expression,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
    ) -> Option<Kind> {
        use BinaryOperator as Op;

        match operator {
            Op::StrictEqual | Op::StrictNotEqual => {
                let left_kind = self.any_value(left);
                let right_kind = self.any_value(right);
                left_kind.and(right_kind).map(|_| Kind::Data)
            }
            Op::LooseEqual | Op::LooseNotEqual => {
                let left_kind = self.any_value(left);
                let right_kind = self.any_value(right);
                let (left_kind, right_kind) = (left_kind?, right_kind?);
                let nullish_literal = is_nullish_literal(left) || is_nullish_literal(right);
                let plain = |kind: &Kind| kind.is_data_like() || *kind == Kind::Raw;

                if !nullish_literal {
                    for (expression, kind) in [(left, &left_kind), (right, &right_kind)] {
                        if !plain(kind) {
                            self.not_data(
                                expression,
                                kind,
                                &format!("an operand of `{}`", operator.as_str()),
                                "loose equality converts its operands; compare SDK objects with `===`",
                            );
                            return None;
                        }
                    }
                }
                Some(Kind::Data)
            }
            Op::Less | Op::Greater | Op::LessEqual | Op::GreaterEqual => {
                let left_kind = self.operand(left, operator.as_str());
                let right_kind = self.operand(right, operator.as_str());
                left_kind.and(right_kind).map(|_| Kind::Data)
            }
            Op::Add => {
                let left_kind = self.operand(left, "+");
                let right_kind = self.operand(right, "+");
                let (left_kind, right_kind) = (left_kind?, right_kind?);
                if left_kind == Kind::Num && right_kind == Kind::Num {
                    Some(Kind::Num)
                } else {
                    Some(Kind::Data)
                }
            }
            Op::Subtract | Op::Multiply | Op::Divide | Op::Remainder | Op::Exponent => {
                let left_kind = self.operand(left, operator.as_str());
                let right_kind = self.operand(right, operator.as_str());
                left_kind.and(right_kind).map(|_| Kind::Num)
            }
            Op::Coalesce | Op::Or => {
                let left_kind = self.value(left);
                let right_kind = self.value(right);
                self.join_branches(whole, left_kind?, right_kind?, left, right)
            }
            Op::And => {
                let left_kind = self.value(left);
                let right_kind = self.value(right);
                let (left_kind, right_kind) = (left_kind?, right_kind?);
                // When `a` is an object kind it is only ever nullish (falsy) or
                // an object (truthy, so `b` is the value). A caught or opaque
                // value may be a falsy primitive that comes through: join.
                let always_an_object = matches!(
                    left_kind,
                    Kind::Obj(_)
                        | Kind::List(_)
                        | Kind::Tuple(_)
                        | Kind::Record(_)
                        | Kind::Promise(_)
                        | Kind::Stream(_)
                );
                if always_an_object {
                    return Some(right_kind);
                }
                self.join_branches(whole, left_kind, right_kind, left, right)
            }
        }
    }

    /// The join K-LOGIC needs, or E-MIXED.
    pub(super) fn join_branches(
        &mut self,
        whole: &Expression,
        left: Kind,
        right: Kind,
        left_expression: &Expression,
        right_expression: &Expression,
    ) -> Option<Kind> {
        if let Some(join) = left.join(&right) {
            return Some(join);
        }

        let both_lists = matches!(left, Kind::List(_) | Kind::Tuple(_) | Kind::Empty)
            && matches!(right, Kind::List(_) | Kind::Tuple(_) | Kind::Empty);
        let left_text = self.text(left_expression.span);
        let right_text = self.text(right_expression.span);

        let write = if both_lists {
            format!("build a new list: [...{left_text}, ...{right_text}]")
        } else {
            let (object_text, data_text) = if left.is_data_like() {
                (right_text.clone(), left_text.clone())
            } else {
                (left_text.clone(), right_text.clone())
            };
            let shown = self.text(whole.span).replace(&data_text, "null");
            let target = self
                .declaring
                .clone()
                .unwrap_or_else(|| object_text.clone());
            format!("use `null` for \"nothing\" (`{shown}`) and test it with `if ({target})`")
        };

        let found = format!(
            "a value that is {} on one branch and {} on the other",
            describe(&left),
            describe(&right)
        );

        self.error(
            ErrorCode::Mixed,
            whole.span,
            found,
            "a value is an SDK object or plain data, never either",
            Some(write),
        );
        None
    }

    /// `c ? a : b` (K-LOGIC; the test may be `Raw`, K-RAW).
    fn conditional(
        &mut self,
        whole: &Expression,
        test: &Expression,
        consequent: &Expression,
        alternate: &Expression,
    ) -> Option<Kind> {
        let test_kind = self.non_fixing(test);
        let left = self.value(consequent);
        let right = self.value(alternate);
        test_kind?;
        self.join_branches(whole, left?, right?, consequent, alternate)
    }

    /// K-AWAIT.
    fn await_expression(&mut self, argument: &Expression) -> Option<Kind> {
        let kind = self.value(argument)?;

        if kind == Kind::Unknown {
            let text = self.text(argument.span);
            self.error(
                ErrorCode::Unknown,
                argument.span,
                format!("`await` on a caught value (`{text}`)"),
                "what was thrown is not known, so awaiting it could run anything it holds",
                Some(format!(
                    "{text} instanceof Error ? {text}.message : String({text})"
                )),
            );
            return None;
        }

        Some(kind.awaited())
    }

    /// `e instanceof Error` (K-BUILTIN): `e` is `Unknown` or data-like.
    fn instance_of(&mut self, left: &Expression) -> Option<Kind> {
        let kind = self.value(left)?;

        if kind == Kind::Unknown || kind.is_data_like() {
            return Some(Kind::Data);
        }

        self.not_data(
            left,
            &kind,
            "`instanceof Error`",
            "only a caught value or plain data is tested with `instanceof Error`",
        );
        None
    }

    /// K-AS: a cast changes no kind, except `[] as T` and `null as T`.
    fn cast(&mut self, inner: &Expression, target: &AsTarget) -> Option<Kind> {
        let AsTarget::Type(annotation) = target else {
            return self.expr(inner);
        };

        match &strip_parens(inner).kind {
            ExpressionKind::Null => self.annotation(annotation),
            ExpressionKind::Array(elements) if elements.is_empty() => {
                let kind = self.annotation(annotation)?;
                // An empty array can stand only for a list or data.
                if Kind::Empty.fits(&kind) {
                    Some(kind)
                } else {
                    Some(Kind::Empty)
                }
            }
            _ => {
                self.annotation(annotation);
                self.expr(inner)
            }
        }
    }
}

/// Whether an expression is the literal `null` or `undefined`.
fn is_nullish_literal(expression: &Expression) -> bool {
    match &strip_parens(expression).kind {
        ExpressionKind::Null => true,
        ExpressionKind::Identifier(ident) => ident.name == "undefined",
        _ => false,
    }
}
