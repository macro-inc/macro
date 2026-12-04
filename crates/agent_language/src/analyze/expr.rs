//! Expressions: names (K-NAME, K-PENDING), literals (K-LIT, K-TEMPLATE,
//! K-ARRAY, K-OBJECT, K-NOFN), member access (K-SDKPROP, K-MEMBER, K-RAW,
//! K-INDEX), operators (K-OP, K-EQ, K-LOGIC), `await` (K-AWAIT) and casts
//! (K-AS).

use std::collections::{BTreeMap, BTreeSet};

use super::Analyzer;
use super::annot::{number_key, property_name};
use super::messages::{describe, member_list, prototype_nouns, receiver_noun, receivers_noun};
use super::method_names::METHOD_NAMES;
use super::report::Resolved;
use super::scope::{BindingId, Decision, Slot};
use crate::ast::{
    ArrayElement, AsTarget, BinaryOperator, Expression, ExpressionKind, Ident, PropertyDefinition,
    PropertyName, TemplateLiteral, UnaryOperator,
};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::{Kind, Receiver};
use crate::table::Lookup;

/// The fields every caught value has (K-MEMBER on `Unknown`).
const ERROR_BASICS: [&str; 3] = ["message", "name", "stack"];

/// The expression inside any parentheses.
pub(super) fn strip_parens(expression: &Expression) -> &Expression {
    let mut current = expression;
    while let ExpressionKind::Paren(inner) = &current.kind {
        current = inner;
    }
    current
}

/// The prototypes defining a built-in method name, when it is one (MethodNames).
pub(super) fn method_prototypes(name: &str) -> Option<&'static [&'static str]> {
    METHOD_NAMES
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()
        .and_then(|index| METHOD_NAMES.get(index))
        .map(|(_, prototypes)| *prototypes)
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
            ExpressionKind::Array(elements) => self.array(elements),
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

    /// K-RAW: a `Raw` expression outside the positions that turn it into a primitive.
    pub(super) fn raw_error(&mut self, expression: &Expression) {
        let expression = strip_parens(expression);

        match &expression.kind {
            ExpressionKind::Member {
                object, property, ..
            } => {
                let prototypes = method_prototypes(&property.name).unwrap_or(&[]);
                let nouns = prototype_nouns(prototypes);
                let object_text = self.text(object.span);
                self.error(
                    ErrorCode::Raw,
                    property.span,
                    format!(
                        "`.{}` read as a value; `{}` is also a built-in method of {nouns}",
                        property.name, property.name
                    ),
                    format!(
                        "on {} this expression would be a function, and data must never hold one",
                        singular_nouns(prototypes)
                    ),
                    Some(format!(
                        "String({object_text}.{name})   (or Number(…), a template `${{{object_text}.{name}}}`, or a comparison)",
                        name = property.name
                    )),
                );
            }
            _ => {
                let text = self.text(expression.span);
                self.error(
                    ErrorCode::Raw,
                    expression.span,
                    format!("`{text}`, which may hold a built-in method, used as a value"),
                    "a field named like a built-in method may be a function, and data must never hold one",
                    Some(format!("String({text})   (or Number(…), a template, or a comparison)")),
                );
            }
        }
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
    fn array(&mut self, elements: &[ArrayElement]) -> Option<Kind> {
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
                    self.mixed_elements(elements, &joined, kind);
                    return None;
                }
            }
        }

        Some(Kind::list(joined))
    }

    fn mixed_elements(&mut self, elements: &[ArrayElement], left: &Kind, right: &Kind) {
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
            .unwrap_or_default();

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

    /// K-SDKPROP and K-MEMBER: `e.p` read without a call.
    fn member(&mut self, object: &Expression, property: &Ident) -> Option<Kind> {
        // `x.length` leaves a pending `x` pending.
        if property.name == "length"
            && let Some((_, start)) = self.pending_binding(object)
        {
            return Some(if start == Kind::Empty {
                Kind::Num
            } else {
                Kind::Data
            });
        }

        if let Some(kind) = self.builtin_member(object, property) {
            return kind;
        }

        let object_kind = self.value(object)?;
        self.read_member(object.span, &object_kind, property)
    }

    /// The read `e.p` on a value of a known kind (also used by K-DESTRUCT).
    pub(super) fn read_member(
        &mut self,
        object: Span,
        object_kind: &Kind,
        property: &Ident,
    ) -> Option<Kind> {
        let name = property.name.as_str();

        match object_kind {
            Kind::Obj(receivers) => self.sdk_property(object, receivers, property),
            // K-MEMBER on data.
            Kind::Data | Kind::Num | Kind::Empty => Some(data_member(name)),
            Kind::Record(fields) => Some(match fields.get(name) {
                Some(kind) => kind.clone(),
                None => data_member(name),
            }),
            Kind::List(_) | Kind::Tuple(_) if name == "length" => Some(Kind::Num),
            Kind::Unknown => {
                if ERROR_BASICS.contains(&name) || self.table.error_fields().contains(name) {
                    return Some(Kind::Data);
                }
                let readable = self.unknown_fields();
                let text = self.text(object);
                self.error(
                    ErrorCode::Unknown,
                    property.span,
                    format!("`.{name}` on a caught value"),
                    format!("what was thrown is not known; only {readable} can be read"),
                    Some(format!(
                        "{text} instanceof Error ? {text}.message : String({text})"
                    )),
                );
                None
            }
            other => {
                self.no_member_on(object, other, property);
                None
            }
        }
    }

    /// E-NOMEMBER on a kind that has no members (lists, promises, streams, …).
    pub(super) fn no_member_on(&mut self, object: Span, kind: &Kind, property: &Ident) {
        let text = self.text(object);
        let name = &property.name;
        let (why, write) = match kind {
            Kind::Promise(_) => (
                "a promise has no fields or methods of its value".to_string(),
                format!("await it first: (await {text}).{name}"),
            ),
            Kind::Stream(_) => (
                "a stream is only iterated with `for await`".to_string(),
                format!("for await (const item of {text}) {{ … }}"),
            ),
            Kind::List(_) | Kind::Tuple(_) => (
                "an array of SDK objects has `length`, an index and its array methods, nothing else".to_string(),
                format!("{text}[0].{name}, or `for (const item of {text})`"),
            ),
            Kind::Nil => ("`null` and `undefined` have no members".to_string(), "test it first".to_string()),
            _ => (
                "this value can only be passed back to the SDK".to_string(),
                "pass it to the SDK call that needs it".to_string(),
            ),
        };

        self.error(
            ErrorCode::NoMember,
            property.span,
            format!("`{name}` on {}", describe(kind)),
            why,
            Some(write),
        );
    }

    /// The fields a caught value has, in words.
    pub(super) fn unknown_fields(&self) -> String {
        let mut names: Vec<String> = ERROR_BASICS
            .iter()
            .map(|name| format!("`{name}`"))
            .collect();
        names.extend(
            self.table
                .error_fields()
                .iter()
                .map(|name| format!("`{name}`")),
        );

        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.join(""),
        }
    }

    /// K-SDKPROP.
    fn sdk_property(
        &mut self,
        object: Span,
        receivers: &BTreeSet<Receiver>,
        property: &Ident,
    ) -> Option<Kind> {
        let name = property.name.as_str();
        let table = self.table;
        let lookups: Vec<(&str, Lookup<'_>)> = receivers
            .iter()
            .map(|receiver| (receiver.as_ref(), table.lookup(receiver, name)))
            .collect();

        // The keys first, so an error below never drops one.
        for (receiver, lookup) in &lookups {
            if let Lookup::Prop(prop) = lookup
                && prop.request
            {
                let resolved = Resolved {
                    receiver,
                    member: name,
                    request: true,
                    hint: prop.hint,
                    declared_in: None,
                };
                self.report.member(&resolved, property.span);
            }
        }

        if let Some((receiver, _)) = lookups.iter().find(|(_, lookup)| *lookup == Lookup::Hidden) {
            self.hidden(receiver, property);
            return None;
        }

        if let Some((receiver, _)) = lookups
            .iter()
            .find(|(_, lookup)| matches!(lookup, Lookup::Call(_)))
        {
            let text = self.text(object);
            self.error(
                ErrorCode::Uncalled,
                property.span,
                format!("`{receiver}.{name}` read without being called"),
                "every SDK call must be written as `object.method(…)` so its permission can be checked before the program runs",
                Some(format!(
                    "call it where you need it: `await {text}.{name}(…)`; to reuse it, wrap it: `const {name} = (…) => {text}.{name}(…);`"
                )),
            );
            return None;
        }

        let mut joined: Option<Kind> = None;
        for (_, lookup) in &lookups {
            if let Lookup::Prop(prop) = lookup {
                joined = match joined {
                    None => Some(prop.kind.clone()),
                    Some(previous) => match previous.join(&prop.kind) {
                        Some(join) => Some(join),
                        None => {
                            self.error(
                                ErrorCode::Mixed,
                                property.span,
                                format!(
                                    "`.{name}`, which is {} on one class and {} on another",
                                    describe(&previous),
                                    describe(&prop.kind)
                                ),
                                "a value is an SDK object or plain data, never either",
                                Some("read it from one class at a time".to_string()),
                            );
                            return None;
                        }
                    },
                };
            }
        }

        if joined.is_none() {
            let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
            self.no_sdk_member(&names, property, false);
        }

        joined
    }

    /// E-HIDDEN.
    pub(super) fn hidden(&mut self, receiver: &str, property: &Ident) {
        let usable = super::messages::member_list(self.table, &[receiver], "");
        let noun = receiver_noun(receiver);
        // `member_list` starts with the receiver noun and "has:".
        let members = usable
            .split_once(" has: ")
            .map(|(_, rest)| {
                rest.split(" (ReadCodeDocs")
                    .next()
                    .unwrap_or(rest)
                    .to_string()
            })
            .unwrap_or_default();

        self.error(
            ErrorCode::Hidden,
            property.span,
            format!("`{}`, an internal member of {noun}", property.name),
            "only the public SDK is available",
            Some(format!(
                "use the SDK method for what you need; {noun} has: {members} (see DescribeCodeTools)"
            )),
        );
    }

    /// E-NOMEMBER on SDK receivers.
    pub(super) fn no_sdk_member(&mut self, receivers: &[&str], property: &Ident, called: bool) {
        let noun = receivers_noun(receivers.iter().copied());
        let found = if receivers.len() == 1 {
            format!("`{}`, which {noun} does not have", property.name)
        } else {
            format!(
                "`{}`, which none of {} has",
                property.name,
                receivers.join(", ")
            )
        };
        let why = if called {
            "the call cannot be matched to an SDK method"
        } else {
            "the property cannot be matched to an SDK member"
        };
        let write = member_list(self.table, receivers, &property.name);
        self.error(ErrorCode::NoMember, property.span, found, why, Some(write));
    }

    /// K-INDEX.
    fn index(
        &mut self,
        whole: &Expression,
        object: &Expression,
        index: &Expression,
    ) -> Option<Kind> {
        let object_kind = self.value(object)?;

        if let Kind::Obj(receivers) = &object_kind {
            let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
            self.sdk_index(whole, object, index, &names);
            return None;
        }

        // `e["p"]` is read as `e.p`.
        if let ExpressionKind::String(key) = &strip_parens(index).kind {
            let property = Ident {
                name: key.to_string_lossy(),
                span: index.span,
            };
            return self.read_member(object.span, &object_kind, &property);
        }

        let literal = match &strip_parens(index).kind {
            ExpressionKind::Number(value) => Some(*value),
            _ => None,
        };

        let key_kind = self.value(index)?;
        if !matches!(key_kind, Kind::Num | Kind::Nil) {
            let text = self.text(index.span);
            let object_text = self.text(object.span);
            self.error(
                ErrorCode::Key,
                index.span,
                format!("`[{text}]` with a key that is not a number"),
                "a computed key could name a built-in member such as `constructor`, so data is read by fixed name or numeric index",
                Some(format!(
                    "use a Map (`{object_text}.get({text})`), loop with `Object.entries({object_text})`, or a fixed name (`{object_text}.name`); for an array position use `[Number({text})]`"
                )),
            );
            return None;
        }

        match object_kind {
            Kind::Data | Kind::Num | Kind::Empty => Some(Kind::Data),
            Kind::List(element) => Some(element.as_ref().clone()),
            Kind::Tuple(positions) => match literal {
                Some(value) => Some(tuple_position(&positions, value)),
                None => self.join_positions(&positions, index.span),
            },
            other => {
                let text = self.text(object.span);
                self.error(
                    ErrorCode::Index,
                    whole.span,
                    format!("`[…]` on {} (`{text}`)", describe(&other)),
                    "only plain data and lists are read by index",
                    Some(match other {
                        Kind::Promise(_) => format!("await it first: (await {text})[…]"),
                        Kind::Record(_) => format!("read its fields by name: `{text}.name`"),
                        _ => "read it another way".to_string(),
                    }),
                );
                None
            }
        }
    }

    /// E-INDEX on an SDK object.
    pub(super) fn sdk_index(
        &mut self,
        whole: &Expression,
        object: &Expression,
        index: &Expression,
        receivers: &[&str],
    ) {
        let text = self.text(object.span);
        let write = match &strip_parens(index).kind {
            ExpressionKind::String(key) => format!("{text}.{}", key.to_string_lossy()),
            _ => format!("{text}.member"),
        };
        let _ = receivers;
        self.error(
            ErrorCode::Index,
            whole.span,
            format!("`[…]` on an SDK object (`{text}`)"),
            "SDK members are named with a dot so every call is visible",
            Some(write),
        );
    }

    /// The join of a tuple's positions (K-INDEX with a non-literal index, K-FOR, K-LISTCALL).
    pub(super) fn join_positions(&mut self, positions: &[Kind], span: Span) -> Option<Kind> {
        let mut joined = Kind::Nil;
        for position in positions {
            match joined.join(position) {
                Some(join) => joined = join,
                None => {
                    self.error(
                        ErrorCode::Mixed,
                        span,
                        format!(
                            "one value from an array holding {} and {}",
                            describe(&joined),
                            describe(position)
                        ),
                        "a value is an SDK object or plain data, never either",
                        Some("read each position with a fixed index (`[0]`, `[1]`)".to_string()),
                    );
                    return None;
                }
            }
        }
        Some(joined)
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
                // When `a` is not data-like it is only ever nullish or kept.
                if !left_kind.is_data_like() {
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

        let found = if both_lists {
            format!(
                "a value that is {} on one branch and {} on the other",
                describe(&left),
                describe(&right)
            )
        } else {
            format!(
                "a value that is {} on one branch and {} on the other",
                describe(&left),
                describe(&right)
            )
        };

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

/// K-MEMBER on data: a built-in method name reads as `Raw`.
fn data_member(name: &str) -> Kind {
    if method_prototypes(name).is_some() {
        Kind::Raw
    } else {
        Kind::Data
    }
}

/// A tuple position by literal index; out of range is `undefined`.
fn tuple_position(positions: &[Kind], value: f64) -> Kind {
    let in_range = value >= 0.0 && value.fract() == 0.0 && value < positions.len() as f64;

    if !in_range {
        return Kind::Nil;
    }

    number_key(value)
        .parse::<usize>()
        .ok()
        .and_then(|index| positions.get(index))
        .cloned()
        .unwrap_or(Kind::Nil)
}

/// Whether an expression is the literal `null` or `undefined`.
fn is_nullish_literal(expression: &Expression) -> bool {
    match &strip_parens(expression).kind {
        ExpressionKind::Null => true,
        ExpressionKind::Identifier(ident) => ident.name == "undefined",
        _ => false,
    }
}

/// "a string or array" from a prototype list.
fn singular_nouns(prototypes: &[&str]) -> String {
    let plural = prototype_nouns(prototypes);
    if prototypes.is_empty() {
        return "a plain data value".to_string();
    }

    let singular: Vec<String> = plural
        .replace(" and ", ", ")
        .split(", ")
        .map(|noun| {
            let word = noun.strip_suffix('s').unwrap_or(noun).to_string();
            word
        })
        .collect();

    let first_article = singular
        .first()
        .map(|word| {
            if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            }
        })
        .unwrap_or("a");
    format!("{first_article} {}", singular.join(" or "))
}
