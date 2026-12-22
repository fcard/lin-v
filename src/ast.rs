use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Top {
  pub text: Vec<Function>,
  pub data: Vec<GlobalDef>,
  pub consts: Vec<ConstDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
  pub name: Symbol,
  pub args: Vec<TypedSymbol>,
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

#[derive(Clone, Debug, PartialEq)]
pub struct ConstDef {
  pub name: Symbol,
  pub ctype: GlobalType,
  pub value: ConstValue,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConstValue {
  Unevaluated(Expr),
  Word(i32),
  Byte(i8),
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum EvaluatedConstValue {
  Word(i32),
  Byte(i8),
}


#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GlobalType {
  Word(usize),
  Byte(usize),
  String(usize)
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
  LetArray(TypedSymbol, Expr, u32),
  LetBlockArray(TypedSymbol, Expr, u32, Vec<Statement>),
  LetTemp(Symbol, Type),
  LetTempArray(Symbol, Type, u32),
  Unlet(Symbol),
  Assignment(Symbol, AssignmentOperator, Expr),
  ArrayAssignment(Symbol, Expr, AssignmentOperator, Expr),
  ArrayToArraySubAssignment(Symbol, u32, Expr),
  ArrayToArraySubAssignmentSym(Symbol, u32, Symbol),
  ArrayAssignmentSym(Symbol, Symbol, Symbol),
  ArrayAssignmentWord(Symbol, Word, Symbol),
  DerefArrayAssignment(Symbol, Expr, AssignmentOperator, Expr),
  Goto(Symbol),
  Label(Symbol),
  Return(Vec<Expr>),
  Call(Symbol, Vec<Expr>),
  System(SystemFunction, Vec<Expr>),
  Block(Vec<Statement>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemFunction {
  Print,
  PrintLn,
  Exit,
  Malloc,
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
  Array(Vec<Expr>),
  Word(Word),
  Byte(Byte),
  Malloc(Box<Expr>),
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
  Reg(GlobalType),
  Stack(GlobalType),
  Global(GlobalType),
  Const(GlobalType),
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

impl GlobalType {
  pub fn ptr_depth(self) -> usize {
    match self {
      GlobalType::Word(n) => n,
      GlobalType::Byte(n) => n,
      GlobalType::String(n) => n + 1,
    }
  }

  pub fn is_byte_type(self) -> bool {
    match self {
      GlobalType::Word(_) => false,
      GlobalType::Byte(n) => n == 0,
      GlobalType::String(n) => false,
    }
  }

  pub fn is_byte_pointer(self) -> bool {
    match self {
      GlobalType::Word(_) => false,
      GlobalType::Byte(n) => n == 1,
      GlobalType::String(n) => n == 0,
    }
  }
}

impl Type {
  pub fn global_type(self) -> GlobalType {
    match self {
      Type::Reg(gt) => gt,
      Type::Stack(gt) => gt,
      Type::Global(gt) => gt,
      Type::Const(gt) => gt,
    }
  }

  fn ptr_depth(self) -> usize {
    self.global_type().ptr_depth()
  }
}

impl ConstValue {
  pub fn evaluated(&self) -> EvaluatedConstValue {
    match self {
      ConstValue::Word(n) => EvaluatedConstValue::Word(*n),
      ConstValue::Byte(n) => EvaluatedConstValue::Byte(*n),
      _ => panic!("const not evaluated yet.")
    }
  }
}

