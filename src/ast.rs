use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Top {
  pub text: Vec<Function>,
  pub data: Vec<GlobalDef>
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
  pub name: Symbol,
  pub args: Vec<Symbol>,
  pub body: Vec<Statement>,
  pub saved: HashMap<Symbol,bool>,
  pub stack: HashMap<Symbol,usize>,
  pub stack_size: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlobalDef {
  pub name: Symbol,
  pub gtype: GlobalType,
  pub value: GlobalValue
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlobalType {
  Word,
  Byte,
  String
}

#[derive(Clone, Debug, PartialEq)]
pub enum GlobalValue {
  Word(Vec<Word>),
  Byte(Vec<Byte>),
  String(String)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
  If(BooleanExpr, Vec<Statement>, Vec<Statement>),
  While(BooleanExpr, Vec<Statement>),
  ForInt(Symbol, Expr, Expr, Vec<Statement>),
  ForArray(Symbol, Expr, Vec<Statement>),
  Let(TypedSymbol, Expr),
  LetBlock(TypedSymbol, Expr, Vec<Statement>),
  LetTemp(Symbol, Type),
  Unlet(Symbol),
  Assignment(Symbol, AssignmentOperator, Expr),
  ArrayAssignment(Symbol, Expr, AssignmentOperator, Expr),
  ArrayAssignmentSym(Symbol, Symbol, Symbol),
  ArrayAssignmentWord(Symbol, Word, Symbol),
  DerefArrayAssignment(Symbol, Expr, AssignmentOperator, Expr),
  Goto(Symbol),
  Label(Symbol),
  Return(Vec<Expr>),
  Call(Symbol, Vec<Expr>),
  System(SystemFunction, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemFunction {
  Print,
  PrintLn,
  Exit,
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AssignmentOperator {
  Eq,
  Add,
  Sub,
  Mul,
  Div,
  LSh,
  RSh,
  Or,
  And
}


#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
  Binary(Box<Expr>, BinaryOperator, Box<Expr>),
  Unary(UnaryOperator, Box<Expr>),
  Boolean(BooleanExpr),
  Ident(Symbol),
  Word(Word),
  Byte(Byte),
  Call(Symbol, Vec<Expr>),
  Index(Box<Expr>, Box<Expr>),
  IndexSym(Symbol, Symbol),
  IndexWord(Symbol, Word),
  Ret(usize),
  Reference(Symbol),
  RefIndex(Symbol, Box<Expr>),
  RefIndexSym(Symbol, Symbol),
  RefIndexWord(Symbol, Word),
  RefSym(Symbol),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinaryOperator {
  Add,
  Sub,
  Mul,
  Div,
  Rem,
  LSh,
  RSh,
  Or,
  And,
  Cmp(ComparisonOperator),
  Chain(BooleanChainOperator),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnaryOperator {
  Not,
  Neg,
  BNot
}

#[derive(Clone, Debug, PartialEq)]
pub enum BooleanExpr {
  Literal(bool),
  Ident(Symbol),
  Comparison(Box<Expr>, ComparisonOperator, Box<Expr>),
  ComparisonSym(Symbol, ComparisonOperator, Symbol),
  Chain(Box<BooleanExpr>, BooleanChainOperator, Box<BooleanExpr>),
  Not(Box<BooleanExpr>)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ComparisonOperator {
  Eq,
  NEq,
  Lt,
  LEq,
  Gt,
  GEq
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BooleanChainOperator {
  Or,
  And
}

#[derive(Hash, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Symbol(pub usize);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypedSymbol(pub Type, pub Symbol);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type {
  RegWord,
  RegByte,
  PtrWord,
  PtrByte,
  StackWord,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Word {
  Signed(i32),
  Unsigned(u32)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Byte {
  Signed(i8),
  Unsigned(u8)
}


