//! The program exactly as written, comments included. The formatter prints this.

use crate::error::Pos;

#[derive(Clone, Debug)]
pub enum TypeKind {
    Named(String),
    List(Box<TypeName>),
    Table(Box<TypeName>, Box<TypeName>),
    /// A field, and the kind of its numbers.
    Numbers(String),
}

#[derive(Clone, Debug)]
pub struct TypeName {
    pub pos: Pos,
    pub kind: TypeKind,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub pos: Pos,
    pub name: String,
    pub ty: TypeName,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Or, And, Eq, Ne, Lt, Le, Gt, Ge, Add, Sub, Mul, Div, Mod,
}

impl BinOp {
    pub fn word(self) -> &'static str {
        use BinOp::*;
        match self {
            Or => "or", And => "and", Eq => "==", Ne => "!=", Lt => "<", Le => "<=",
            Gt => ">", Ge => ">=", Add => "+", Sub => "-", Mul => "*", Div => "/", Mod => "mod",
        }
    }
    pub fn level(self) -> u8 {
        use BinOp::*;
        match self {
            Or => 1,
            And => 2,
            Eq | Ne | Lt | Le | Gt | Ge => 4,
            Add | Sub => 5,
            Mul | Div | Mod => 6,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TextPart {
    Lit(String),
    Code(Expr),
}

#[derive(Clone, Debug)]
pub struct FieldInit {
    pub pos: Pos,
    pub name: String,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub pos: Pos,
    pub kind: ExprKind,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Whole(i64),
    Real(f64),
    Truth(bool),
    Text(Vec<TextPart>),
    Name(String),
    SelfBody,
    List(Vec<Expr>),
    EmptyList(TypeName),
    /// Keys and what they lead to.
    Table(Vec<(Expr, Expr)>),
    EmptyTable(TypeName, TypeName),
    /// Something that can fail, and the value to use then.
    Else(Box<Expr>, Box<Expr>),
    /// A new field: the kind of its numbers, and how many of them ('with'), or what to make it from ('from').
    Numbers(String, bool, Box<Expr>),
    /// One function for each number in a range, all at once: the call, the name, and from where to where.
    Crew(Box<Expr>, String, Box<Expr>, Box<Expr>),
    /// Turn JSON into a value of this type.
    Read(TypeName, Box<Expr>),
    Shape(String, Vec<FieldInit>),
    Launch(String, Vec<FieldInit>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// thing.name(args): a dock call, or the address part of 'send'.
    Method(Box<Expr>, String, Vec<Expr>),
    Member(Box<Expr>, String),
    /// Only in tests: whether an action was used, with these values if there are any.
    Did(Box<Expr>, String, Option<Vec<Expr>>),
    Index(Box<Expr>, Box<Expr>),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub pos: Pos,
    pub blank_before: bool,
    pub kind: StmtKind,
    pub trailing: Option<String>,
}

pub type Block = Vec<Stmt>;

#[derive(Clone, Debug)]
pub enum StmtKind {
    Comment(String),
    Create(String, Expr),
    Set(Expr, Expr),
    Add(Expr, Expr),
    Remove(Expr),
    /// Leave a function because it can't do its work, saying why.
    Fail(Expr),
    /// A step that can fail, a name for the problem, and what to do then.
    Rescue(Box<StmtKind>, Option<String>, Block),
    If(Vec<(Expr, Block)>, Option<Block>),
    While(Expr, Block),
    Orbit(Block),
    ForRange(String, Expr, Expr, Block),
    ForEach(String, Expr, Block),
    Return(Option<Expr>),
    Stop,
    Skip,
    Link(Expr, Expr),
    Send(Expr),
    Emit(String, Vec<Expr>),
    Expr(Expr),
    /// Something that is always true here. If it isn't, the program stops.
    Pledge(Expr),
    /// Only in tests, from here on.
    Expect(Expr),
    /// The power goes at every moment of these steps.
    Cut(Block),
    /// What an action does in this test: gives these values one after the other, or fails.
    Gives(Expr, String, Vec<Expr>),
    Fails(Expr, String, Expr),
    /// A signal of a dock comes now.
    Comes(Expr, String, Vec<Expr>),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub pos: Pos,
    pub blank_before: bool,
    pub kind: ItemKind,
    pub trailing: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ItemKind {
    Comment(String),
    Dock(Vec<(String, Pos)>),
    /// Another file that belongs to the program.
    Use(String),
    /// A name for something that never changes, for the whole program.
    Name(String, Expr),
    Shape(String, Vec<Member>),
    Fn(String, Vec<Param>, Option<TypeName>, Block),
    Body(String, Vec<Member>),
    Mission(Block),
    Test(Test),
}

/// Something to try, beside the code that it is about.
#[derive(Clone, Debug)]
pub struct Test {
    pub name: String,
    /// Values to make up.
    pub any: Vec<Param>,
    /// Whether to try signals in every order.
    pub orders: bool,
    /// A recording that has to end well.
    pub from: Option<String>,
    pub block: Block,
}

/// A line inside a shape or body.
#[derive(Clone, Debug)]
pub struct Member {
    pub pos: Pos,
    pub blank_before: bool,
    pub kind: MemberKind,
    pub trailing: Option<String>,
}

#[derive(Clone, Debug)]
pub enum MemberKind {
    Comment(String),
    Typed(Param),
    Field(String, Expr),
    Emits(String, Vec<Param>),
    On(String, Vec<Param>, Block),
    /// An 'on' that an AI may use too.
    Tool(Tool),
    /// Something about its fields that is always true.
    Pledge(Expr),
}

#[derive(Clone, Debug)]
pub struct Tool {
    /// "look", "ask" or "free".
    pub level: String,
    /// Free although it does something risky.
    pub anyway: bool,
    pub name: String,
    pub params: Vec<Param>,
    pub what: String,
    /// At most once in this many seconds; 0 for as often as someone wants.
    pub every: f64,
    pub block: Block,
}
