//! The typed syntax tree of an accepted program.
//!
//! It can hold only the subset of section 2 of `docs/design/agent-language.md`:
//! one type per kept production, every node with its [`Span`]. Types,
//! `as T` and `!` are kept because the analyzer reads them (K-ANNOT, K-AS);
//! parentheses are kept as [`ExpressionKind::Paren`]. Literals hold their
//! cooked values.

use crate::diagnostic::Span;

/// `Module : ModuleBody`: the whole program.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    /// The module items in text order.
    pub items: Vec<ModuleItem>,
    /// The whole source.
    pub span: Span,
}

/// `ModuleItem`.
#[derive(Debug, Clone, PartialEq)]
pub enum ModuleItem {
    /// `ExportDeclaration : export AsyncFunctionDeclaration` (G5: `main`).
    Export {
        /// The `export` keyword.
        export: Span,
        /// The exported async function.
        function: FunctionDeclaration,
        /// From `export` to the end of the function.
        span: Span,
    },
    /// A top-level `HoistableDeclaration`.
    Function(FunctionDeclaration),
    /// A top-level `LexicalDeclaration`.
    Lexical(LexicalDeclaration),
}

/// A name as written: an `Identifier`, `BindingIdentifier`,
/// `IdentifierReference` or `IdentifierName`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    /// The ASCII text of the name.
    pub name: String,
    /// Where it is written.
    pub span: Span,
}

/// A string value as JavaScript holds it: UTF-16 code units, which may
/// include lone surrogates (`'\uD800'`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct JsString {
    /// The code units.
    pub units: Vec<u16>,
}

impl JsString {
    /// The value from Rust text.
    pub fn from_text(text: &str) -> Self {
        Self {
            units: text.encode_utf16().collect(),
        }
    }

    /// The value as Rust text, or `None` when it holds a lone surrogate.
    pub fn to_rust_string(&self) -> Option<String> {
        String::from_utf16(&self.units).ok()
    }

    /// The value as Rust text, with lone surrogates replaced by U+FFFD.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    /// Whether the value equals `text`.
    pub fn eq_str(&self, text: &str) -> bool {
        self.units.iter().copied().eq(text.encode_utf16())
    }
}

// --- Statements and declarations (2.3) ---

/// `Block : { StatementList opt }`, also a function body.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The `StatementListItem`s.
    pub statements: Vec<Statement>,
    /// From `{` to `}`.
    pub span: Span,
}

/// A `StatementListItem`: a `Statement` or a `Declaration`.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// Which statement.
    pub kind: StatementKind,
    /// From its first token to its last (including `;`).
    pub span: Span,
}

/// The kept statements and declarations.
#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    /// `BlockStatement`.
    Block(Block),
    /// `EmptyStatement : ;`.
    Empty,
    /// `ExpressionStatement : Expression ;`.
    Expression(Expression),
    /// `IfStatement`.
    If {
        /// The condition.
        test: Expression,
        /// The statement run when it holds.
        consequent: Box<Statement>,
        /// The `else` statement.
        alternate: Option<Box<Statement>>,
    },
    /// `while ( Expression ) Statement`.
    While {
        /// The condition.
        test: Expression,
        /// The loop body.
        body: Box<Statement>,
    },
    /// `for ( LexicalDeclaration Expression opt ; Expression opt ) Statement`.
    For {
        /// The declaration, with its `;`.
        init: LexicalDeclaration,
        /// The condition.
        test: Option<Expression>,
        /// The update clause (G3 allows an assignment here).
        update: Option<Expression>,
        /// The loop body.
        body: Box<Statement>,
    },
    /// `for ( ForDeclaration of AssignmentExpression ) Statement`, and the
    /// `for await` form.
    ForOf {
        /// `for await`.
        is_await: bool,
        /// `let` or `const`.
        kind: LetOrConst,
        /// The `ForBinding`.
        binding: BindingTarget,
        /// The iterated expression.
        iterable: Expression,
        /// The loop body.
        body: Box<Statement>,
    },
    /// `continue ;`.
    Continue,
    /// `break ;`.
    Break,
    /// `return Expression opt ;`.
    Return(Option<Expression>),
    /// `throw Expression ;`.
    Throw(Expression),
    /// `TryStatement`.
    Try {
        /// The `try` block.
        block: Block,
        /// The `Catch`.
        handler: Option<CatchClause>,
        /// The `Finally` block.
        finalizer: Option<Block>,
    },
    /// A `HoistableDeclaration`.
    Function(FunctionDeclaration),
    /// A `LexicalDeclaration`.
    Lexical(LexicalDeclaration),
}

/// `Catch : catch ( CatchParameter ) Block | catch Block`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatchClause {
    /// `CatchParameter : BindingIdentifier TypeAnnotation opt`.
    pub param: Option<CatchParameter>,
    /// The handler block.
    pub body: Block,
    /// From `catch` to the end of the block.
    pub span: Span,
}

/// `CatchParameter : BindingIdentifier TypeAnnotation opt`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatchParameter {
    /// The caught value's name.
    pub name: Ident,
    /// Its annotation (`unknown`, `any`); never trusted (K-TRY).
    pub type_annotation: Option<Type>,
}

/// `LetOrConst`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LetOrConst {
    /// `let`.
    Let,
    /// `const`.
    Const,
}

/// `LexicalDeclaration : LetOrConst BindingList ;`.
#[derive(Debug, Clone, PartialEq)]
pub struct LexicalDeclaration {
    /// `let` or `const`.
    pub kind: LetOrConst,
    /// The `BindingList`.
    pub bindings: Vec<LexicalBinding>,
    /// From the keyword to the `;`.
    pub span: Span,
}

/// `LexicalBinding`.
#[derive(Debug, Clone, PartialEq)]
pub struct LexicalBinding {
    /// A `BindingIdentifier` or `BindingPattern` (a pattern always has an
    /// initializer).
    pub target: BindingTarget,
    /// `TypeAnnotation opt`.
    pub type_annotation: Option<Type>,
    /// `Initializer opt`.
    pub init: Option<Expression>,
    /// From the target to the end of the initializer.
    pub span: Span,
}

/// `BindingIdentifier` or `BindingPattern`.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingTarget {
    /// `BindingIdentifier`.
    Identifier(Ident),
    /// `ObjectBindingPattern`.
    Object(ObjectBindingPattern),
    /// `ArrayBindingPattern`.
    Array(ArrayBindingPattern),
}

/// `ObjectBindingPattern`.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectBindingPattern {
    /// The `BindingPropertyList`.
    pub properties: Vec<BindingProperty>,
    /// `BindingRestProperty : ... BindingIdentifier`.
    pub rest: Option<Ident>,
    /// From `{` to `}`.
    pub span: Span,
}

/// `BindingProperty`.
#[derive(Debug, Clone, PartialEq)]
pub enum BindingProperty {
    /// `SingleNameBinding : BindingIdentifier Initializer opt`.
    Single {
        /// The name, which is also the property read.
        name: Ident,
        /// The default.
        init: Option<Expression>,
        /// From the name to the end of the default.
        span: Span,
    },
    /// `LiteralPropertyName : BindingElement`.
    Property {
        /// The property read.
        key: LiteralPropertyName,
        /// What it binds.
        value: BindingElement,
        /// From the key to the end of the element.
        span: Span,
    },
}

/// `ArrayBindingPattern`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayBindingPattern {
    /// The elements; `None` is an `Elision` hole.
    pub elements: Vec<Option<BindingElement>>,
    /// `BindingRestElement : ... BindingIdentifier`.
    pub rest: Option<Ident>,
    /// From `[` to `]`.
    pub span: Span,
}

/// `BindingElement : SingleNameBinding | BindingPattern Initializer opt`.
#[derive(Debug, Clone, PartialEq)]
pub struct BindingElement {
    /// The name or nested pattern.
    pub target: BindingTarget,
    /// The default.
    pub init: Option<Expression>,
    /// From the target to the end of the default.
    pub span: Span,
}

/// `LiteralPropertyName : IdentifierName | StringLiteral | NumericLiteral`.
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralPropertyName {
    /// An `IdentifierName` (may be a reserved word).
    Identifier(Ident),
    /// A `StringLiteral`, cooked.
    String {
        /// The cooked value.
        value: JsString,
        /// Where it is written.
        span: Span,
    },
    /// A `NumericLiteral`.
    Number {
        /// The value.
        value: f64,
        /// Where it is written.
        span: Span,
    },
}

impl LiteralPropertyName {
    /// Where the name is written.
    pub fn span(&self) -> Span {
        match self {
            Self::Identifier(ident) => ident.span,
            Self::String { span, .. } | Self::Number { span, .. } => *span,
        }
    }
}

/// `FunctionDeclaration` and `AsyncFunctionDeclaration`.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    /// `async function`.
    pub is_async: bool,
    /// The `BindingIdentifier`.
    pub name: Ident,
    /// The `FormalParameters`.
    pub params: Vec<FormalParameter>,
    /// The result type, `TypeAnnotation opt`.
    pub return_type: Option<Type>,
    /// The `FunctionBody`.
    pub body: Block,
    /// From `async` or `function` to `}`.
    pub span: Span,
}

/// `FormalParameter`.
#[derive(Debug, Clone, PartialEq)]
pub struct FormalParameter {
    /// A `BindingIdentifier` or `BindingPattern`.
    pub target: BindingTarget,
    /// TypeScript's optional marker `?` (identifiers only).
    pub optional: bool,
    /// `TypeAnnotation opt`.
    pub type_annotation: Option<Type>,
    /// `Initializer opt` (identifiers only).
    pub init: Option<Expression>,
    /// From the target to the end of the initializer.
    pub span: Span,
}

/// `ArrowFunction` and `AsyncArrowFunction`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArrowFunction {
    /// `async`.
    pub is_async: bool,
    /// The `ArrowParameters`.
    pub params: Vec<FormalParameter>,
    /// The `ConciseBody`.
    pub body: ArrowBody,
}

/// `ConciseBody`.
#[derive(Debug, Clone, PartialEq)]
pub enum ArrowBody {
    /// `[lookahead ≠ {] AssignmentExpression`.
    Expression(Box<Expression>),
    /// `{ FunctionBody }`.
    Block(Block),
}

// --- Expressions (2.4) ---

/// An expression node.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    /// Which expression.
    pub kind: ExpressionKind,
    /// From its first token to its last.
    pub span: Span,
}

/// The kept expression forms.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    /// `IdentifierReference`.
    Identifier(Ident),
    /// `NullLiteral`.
    Null,
    /// `BooleanLiteral`.
    Boolean(bool),
    /// `NumericLiteral`, rounded as ECMAScript rounds it.
    Number(f64),
    /// `StringLiteral`, cooked.
    String(JsString),
    /// `RegularExpressionLiteral`.
    Regex {
        /// The `RegularExpressionBody`, as written.
        pattern: String,
        /// The `RegularExpressionFlags`.
        flags: String,
    },
    /// `TemplateLiteral` (never tagged).
    Template(TemplateLiteral),
    /// `ArrayLiteral` (no holes).
    Array(Vec<ArrayElement>),
    /// `ObjectLiteral`.
    Object(Vec<PropertyDefinition>),
    /// `ParenthesizedExpression : ( Expression )`.
    Paren(Box<Expression>),
    /// `ArrowFunction` / `AsyncArrowFunction`.
    Arrow(ArrowFunction),
    /// `. IdentifierName` or `?. IdentifierName`.
    Member {
        /// The object.
        object: Box<Expression>,
        /// The `IdentifierName` (may be a reserved word; never a G7 name).
        property: Ident,
        /// Written with `?.`.
        optional: bool,
    },
    /// `[ Expression ]` or `?.[ Expression ]`.
    Index {
        /// The object.
        object: Box<Expression>,
        /// The key.
        index: Box<Expression>,
        /// Written with `?.[`.
        optional: bool,
    },
    /// `CallExpression` / `OptionalChain Arguments`: a callee and its
    /// `Arguments` (never `?.(`).
    Call {
        /// The callee.
        callee: Box<Expression>,
        /// The arguments.
        arguments: Vec<Argument>,
    },
    /// TypeScript's non-null assertion `e!`.
    NonNull(Box<Expression>),
    /// `new IdentifierReference TypeArguments opt Arguments` (G8).
    New {
        /// `Date`, `Map`, `Set` or `Error`.
        callee: Ident,
        /// The ignored type arguments (`new Map<string, number>()`).
        type_arguments: Vec<Type>,
        /// The arguments.
        arguments: Vec<Argument>,
    },
    /// `typeof`, unary `+`, `-`, `!`.
    Unary {
        /// The operator.
        operator: UnaryOperator,
        /// The operand.
        argument: Box<Expression>,
    },
    /// `AwaitExpression : await UnaryExpression`.
    Await(Box<Expression>),
    /// `UpdateExpression` with `++` or `--` (G3: statements only).
    Update {
        /// `++` or `--`.
        operator: UpdateOperator,
        /// Written before the operand.
        prefix: bool,
        /// The target.
        argument: Box<Expression>,
    },
    /// A binary or logical operator.
    Binary {
        /// The operator.
        operator: BinaryOperator,
        /// The left operand.
        left: Box<Expression>,
        /// The right operand.
        right: Box<Expression>,
    },
    /// `RelationalExpression instanceof IdentifierReference`.
    InstanceOf {
        /// The tested value.
        left: Box<Expression>,
        /// The class name (S2: `Error`).
        right: Ident,
    },
    /// `RelationalExpression as Type` and `as const`.
    As {
        /// The expression.
        expression: Box<Expression>,
        /// The asserted type.
        target: AsTarget,
    },
    /// `ShortCircuitExpression ? AssignmentExpression : AssignmentExpression`.
    Conditional {
        /// The condition.
        test: Box<Expression>,
        /// The value when it holds.
        consequent: Box<Expression>,
        /// The value otherwise.
        alternate: Box<Expression>,
    },
    /// `LeftHandSideExpression AssignmentOperator AssignmentExpression`
    /// (G3: statements and `for` updates only).
    Assign {
        /// The operator.
        operator: AssignOperator,
        /// The target: a name or a non-optional member expression.
        target: Box<Expression>,
        /// The value.
        value: Box<Expression>,
    },
}

/// What `as` asserts.
#[derive(Debug, Clone, PartialEq)]
pub enum AsTarget {
    /// `as Type`.
    Type(Type),
    /// `as const`.
    Const(Span),
}

/// `TemplateLiteral`: `quasis` has one more element than `expressions`.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateLiteral {
    /// The cooked text pieces, in order.
    pub quasis: Vec<TemplateElement>,
    /// The substitutions, in order.
    pub expressions: Vec<Expression>,
}

/// A `TemplateCharacters` piece of a template, cooked.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateElement {
    /// The cooked value (CR and CRLF read as LF).
    pub cooked: JsString,
    /// The piece with its delimiters (`` ` ``, `${`, `}`).
    pub span: Span,
}

/// An `ElementList` entry.
#[derive(Debug, Clone, PartialEq)]
pub enum ArrayElement {
    /// `AssignmentExpression`.
    Expression(Expression),
    /// `SpreadElement : ... AssignmentExpression`.
    Spread {
        /// The spread value.
        argument: Expression,
        /// From `...` to the end of the value.
        span: Span,
    },
}

/// An `ArgumentList` entry.
#[derive(Debug, Clone, PartialEq)]
pub enum Argument {
    /// `AssignmentExpression`.
    Expression(Expression),
    /// `... AssignmentExpression`.
    Spread {
        /// The spread value.
        argument: Expression,
        /// From `...` to the end of the value.
        span: Span,
    },
}

/// `PropertyDefinition`.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyDefinition {
    /// `IdentifierReference`: `{ name }`.
    Shorthand(Ident),
    /// `PropertyName : AssignmentExpression`.
    Property {
        /// The key.
        key: PropertyName,
        /// The value.
        value: Expression,
        /// From the key to the end of the value.
        span: Span,
    },
    /// `... AssignmentExpression`.
    Spread {
        /// The spread value.
        argument: Expression,
        /// From `...` to the end of the value.
        span: Span,
    },
}

/// `PropertyName : LiteralPropertyName | ComputedPropertyName`.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyName {
    /// `LiteralPropertyName`.
    Literal(LiteralPropertyName),
    /// `ComputedPropertyName : [ AssignmentExpression ]`.
    Computed {
        /// The key expression.
        expression: Box<Expression>,
        /// From `[` to `]`.
        span: Span,
    },
}

/// The kept unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOperator {
    /// `typeof`.
    Typeof,
    /// `+`.
    Plus,
    /// `-`.
    Minus,
    /// `!`.
    Not,
}

impl UnaryOperator {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Typeof => "typeof",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Not => "!",
        }
    }
}

/// `++` or `--`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdateOperator {
    /// `++`.
    Increment,
    /// `--`.
    Decrement,
}

impl UpdateOperator {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Increment => "++",
            Self::Decrement => "--",
        }
    }
}

/// The kept binary and logical operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOperator {
    /// `||`.
    Or,
    /// `&&`.
    And,
    /// `??`.
    Coalesce,
    /// `==`.
    LooseEqual,
    /// `!=`.
    LooseNotEqual,
    /// `===`.
    StrictEqual,
    /// `!==`.
    StrictNotEqual,
    /// `<`.
    Less,
    /// `>`.
    Greater,
    /// `<=`.
    LessEqual,
    /// `>=`.
    GreaterEqual,
    /// `+`.
    Add,
    /// `-`.
    Subtract,
    /// `*`.
    Multiply,
    /// `/`.
    Divide,
    /// `%`.
    Remainder,
    /// `**`.
    Exponent,
}

impl BinaryOperator {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Or => "||",
            Self::And => "&&",
            Self::Coalesce => "??",
            Self::LooseEqual => "==",
            Self::LooseNotEqual => "!=",
            Self::StrictEqual => "===",
            Self::StrictNotEqual => "!==",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Exponent => "**",
        }
    }
}

/// `=`, `AssignmentOperator`, and the logical assignments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssignOperator {
    /// `=`.
    Assign,
    /// `+=`.
    Add,
    /// `-=`.
    Subtract,
    /// `*=`.
    Multiply,
    /// `/=`.
    Divide,
    /// `%=`.
    Remainder,
    /// `**=`.
    Exponent,
    /// `&&=`.
    And,
    /// `||=`.
    Or,
    /// `??=`.
    Coalesce,
}

impl AssignOperator {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Assign => "=",
            Self::Add => "+=",
            Self::Subtract => "-=",
            Self::Multiply => "*=",
            Self::Divide => "/=",
            Self::Remainder => "%=",
            Self::Exponent => "**=",
            Self::And => "&&=",
            Self::Or => "||=",
            Self::Coalesce => "??=",
        }
    }
}

// --- Types (2.5) ---

/// A `Type` node.
#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    /// Which type form.
    pub kind: TypeKind,
    /// Where it is written.
    pub span: Span,
}

/// The kept type forms.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// `UnionType`: two or more members, in order.
    Union(Vec<Type>),
    /// `ParenthesizedType : ( Type )`.
    Paren(Box<Type>),
    /// `PredefinedType`.
    Predefined(PredefinedType),
    /// `TypeReference : TypeName TypeArguments opt`.
    Reference {
        /// The `TypeName`.
        name: Ident,
        /// The `TypeArguments`, empty when absent.
        arguments: Vec<Type>,
    },
    /// `ObjectType : { TypeBody opt }`.
    Object(Vec<PropertySignature>),
    /// `ArrayType : PrimaryType [ ]`.
    Array(Box<Type>),
    /// `TupleType : [ TupleElementTypes opt ]`.
    Tuple(Vec<Type>),
    /// `LiteralType`.
    Literal(LiteralType),
}

/// `PredefinedType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PredefinedType {
    /// `any`.
    Any,
    /// `unknown`.
    Unknown,
    /// `number`.
    Number,
    /// `boolean`.
    Boolean,
    /// `string`.
    String,
    /// `void`.
    Void,
    /// `null`.
    Null,
    /// `undefined`.
    Undefined,
    /// `never`.
    Never,
    /// `object`.
    Object,
}

impl PredefinedType {
    /// The keyword as written.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Unknown => "unknown",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::String => "string",
            Self::Void => "void",
            Self::Null => "null",
            Self::Undefined => "undefined",
            Self::Never => "never",
            Self::Object => "object",
        }
    }
}

/// `LiteralType`.
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralType {
    /// `StringLiteral`, cooked.
    String(JsString),
    /// `NumericLiteral` or `- NumericLiteral` (the value carries the sign).
    Number(f64),
    /// `true` or `false`.
    Boolean(bool),
}

/// `PropertySignature : LiteralPropertyName ? opt TypeAnnotation`.
#[derive(Debug, Clone, PartialEq)]
pub struct PropertySignature {
    /// The property's name.
    pub name: LiteralPropertyName,
    /// Written with `?`.
    pub optional: bool,
    /// The property's type.
    pub type_annotation: Type,
    /// From the name to the end of the type.
    pub span: Span,
}
