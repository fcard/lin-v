use crate::saved::*;
use crate::return_type::*;
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Meta {
  StartLoop,
  EndLoop,
  StartScope,
  EndScope,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Top {
  pub text: Vec<Function>,
  pub data: Vec<GlobalDef>,
  pub consts: Vec<ConstDef>,
  pub structs: HashMap<Symbol, StructDef>,
  pub sounds: Vec<Vec<u8>>,
  pub nargs: Symbol,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ReturnType {
  Init,
  Unknown,
  Consistent(Vec<GlobalType>),
  Inconsistent
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
  pub name: Symbol,
  pub args: Vec<TypedSymbol>,
  pub body: Vec<Statement>,
  pub saved: HashMap<Symbol,bool>,
  pub stack: Stack,
  pub stack_size: usize,
  pub return_type: ReturnType,
  pub nargs_required: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlobalDef {
  pub name: Symbol,
  pub gtype: GlobalType,
  pub value: GlobalValue
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Field {
  pub gtype: GlobalType,
  pub offset: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StructDef {
  pub name: Symbol,
  pub fields: HashMap<Symbol, Field>,
  pub field_order: Vec<Symbol>,
  pub size: usize,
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
  String(usize),
  Struct(Symbol,usize),
  Closure(Symbol, usize),
  Function(Symbol, usize),
  Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GlobalValue {
  Word(Vec<Word>),
  Byte(Vec<Byte>),
  String(String)
}


#[derive(Clone, Debug, PartialEq)]
pub enum LValue {
  Sym(Symbol),
  Index(Box<LValue>, Expr),
  Dot(Box<LValue>, Symbol),
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum SimpleIndex {
  Immediate(i16),
  Word(i32),
  Loc(SymLoc)
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SymLoc(pub Symbol, pub GlobalType, pub i16);

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
  If(BooleanExpr, Vec<Statement>, Vec<Statement>),
  While(BooleanExpr, Vec<Statement>),
  ForInt(Symbol, Expr, Expr, Vec<Statement>),
  ForArray(Symbol, Expr, Vec<Statement>),
  Let(TypedSymbol, Expr),
  LetBlock(TypedSymbol, Expr, Vec<Statement>),
  LetMulti(Vec<TypedSymbol>, Expr),
  LetMultiBlock(Vec<TypedSymbol>, Expr, Vec<Statement>),
  LetArray(TypedSymbol, Expr, u32),
  LetBlockArray(TypedSymbol, Expr, u32, Vec<Statement>),
  LetTemp(Symbol, Type),
  LetTempArray(Symbol, Type, u32),
  Unlet(Symbol),
  Assignment(LValue, AssignmentOperator, Expr),
  AssignmentLoc(SymLoc, Expr),
  AssignmentRefField(SymLoc, i16, GlobalType, Expr),
  ArrayAssignment(LValue, Expr, AssignmentOperator, Expr),
  ArrayAssignmentLoc(SymLoc, SimpleIndex, SymLoc),
  ArrayToArraySubAssignment(SymLoc, u32, Expr),
  ArrayToArraySubAssignmentLoc(SymLoc, u32, SymLoc),
  ArrayAssignmentSym(SymLoc, Symbol, Symbol),
  ArrayAssignmentWord(SymLoc, Word, Symbol),
  DerefArrayAssignment(LValue, Expr, AssignmentOperator, Expr),
  Goto(Symbol),
  Label(Symbol),
  Return(Vec<Expr>),
  Call(Expr, Vec<Expr>),
  CallLoc(SymLoc, Vec<Expr>),
  System(SystemFunction, Vec<Expr>),
  Block(Vec<Statement>),
  Meta(Meta),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemFunction {
  Break,
  Free,
  Print,
  PrintLn,
  FastCopy,
  Sleep,
  SleepFrame,
  WindowNew,
  WindowClose,
  ImageLoad,
  ImageInclude,
  ImageClear,
  ImageShow,
  SoundInclude,
  SoundPlay,
  SoundResume,
  SoundResumeQueue,
  SoundPause,
  SoundStop,
  SoundWait,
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
  LValue(Box<LValue>),
  Array(Vec<Expr>),
  Word(Word),
  Byte(Byte),
  Malloc(Box<Expr>),
  SizeOf(GlobalType),
  Call(Box<Expr>, Vec<Expr>),
  Index(Box<Expr>, Box<Expr>),
  Closure(Symbol),
  Loc(SymLoc),
  LocIndex(SymLoc, SimpleIndex),
  Ret(usize),
  Reference(Box<LValue>),
  RefIndex(Box<LValue>, Box<Expr>),
  RefLocIndex(SymLoc, SimpleIndex),
  RefLoc(SymLoc),
  RefField(SymLoc, i16, GlobalType),
  RefRefField(SymLoc, i16, GlobalType),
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
  Dot,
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
  Loc(SymLoc),
  Comparison(Box<Expr>, ComparisonOperator, Box<Expr>),
  ComparisonSym(SymLoc, ComparisonOperator, SymLoc),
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
      GlobalType::Struct(_,n) => n,
      GlobalType::Closure(_,n) => n,
      GlobalType::Function(_,n) => n,
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn is_byte_type(self) -> bool {
    match self {
      GlobalType::Word(_) => false,
      GlobalType::Byte(n) => n == 0,
      GlobalType::String(n) => false,
      GlobalType::Struct(_,_) => false,
      GlobalType::Closure(_,_) => false,
      GlobalType::Function(_,_) => false,
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn is_byte_pointer(self) -> bool {
    match self {
      GlobalType::Word(_) => false,
      GlobalType::Byte(n) => n == 1,
      GlobalType::String(n) => n == 0,
      GlobalType::Struct(_,_) => false,
      GlobalType::Closure(_,_) => false,
      GlobalType::Function(_,_) => false,
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn size(self, st: &HashMap<Symbol, StructDef>) -> usize {
    match self {
      GlobalType::Word(_) => 4,
      GlobalType::Byte(0) => 1,
      GlobalType::Byte(_) => 4,
      GlobalType::String(_) => 4,
      GlobalType::Struct(name,_) => st.get(&name).unwrap().size,
      GlobalType::Closure(_,0) => 8,
      GlobalType::Closure(_,_) => 4,
      GlobalType::Function(_,0) => panic!("function has no size"),
      GlobalType::Function(_,n) => 4,
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn deref(self) -> GlobalType {
    match self {
      GlobalType::Word(0) => panic!("cannot deref word"),
      GlobalType::Byte(0) => panic!("cannot deref byte"),
      GlobalType::String(0) => todo!(),
      GlobalType::Struct(name,0) => panic!("cannot deref struct"),
      GlobalType::Closure(name,0) => panic!("cannot deref closure"),
      GlobalType::Function(name,0) => panic!("cannot deref function"),
      GlobalType::Word(n) => GlobalType::Word(n-1),
      GlobalType::Byte(n) => GlobalType::Byte(n-1),
      GlobalType::String(n) => GlobalType::String(n-1),
      GlobalType::Struct(name,n) => GlobalType::Struct(name,n-1),
      GlobalType::Closure(name,n) => GlobalType::Closure(name,n-1),
      GlobalType::Function(name,n) => GlobalType::Function(name,n-1),
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn sref(self) -> GlobalType {
    match self {
      GlobalType::Word(n) => GlobalType::Word(n+1),
      GlobalType::Byte(n) => GlobalType::Byte(n+1),
      GlobalType::String(n) => GlobalType::String(n+1),
      GlobalType::Struct(name,n) => GlobalType::Struct(name,n+1),
      GlobalType::Closure(name,n) => GlobalType::Closure(name,n+1),
      GlobalType::Function(name,n) => GlobalType::Function(name,n+1),
      GlobalType::Unknown => panic!("unknown type"),
    }
  }

  pub fn getfield(self, field: Symbol, st: &HashMap<Symbol, StructDef>) -> &Field {
    match self {
      GlobalType::Word(0) => panic!("word has no fields"),
      GlobalType::Byte(0) => panic!("byte has no fields"),
      GlobalType::String(0) => panic!("string has no fields"),
      GlobalType::Struct(stname,0) => {
        let sdef = st.get(&stname).unwrap();
        return sdef.fields.get(&field).unwrap();
      }
      GlobalType::Struct(stname,1) => {
        let sdef = st.get(&stname).unwrap();
        return sdef.fields.get(&field).unwrap();
      }
      GlobalType::Unknown => panic!("unknown type"),
      a => panic!("pointer has no fields: {:?}", a)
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

  pub fn subs(self, newgt: GlobalType) -> Type {
    match self {
      Type::Reg(gt) => Type::Reg(newgt),
      Type::Stack(gt) => Type::Stack(newgt),
      Type::Global(gt) => Type::Global(newgt),
      Type::Const(gt) => Type::Const(newgt),
    }
  }

  pub fn deref(self) -> Type {
    match self {
      Type::Reg(gt) => Type::Reg(gt.deref()),
      Type::Stack(gt) => Type::Stack(gt.deref()),
      Type::Global(gt) => Type::Global(gt.deref()),
      Type::Const(gt) => Type::Const(gt.deref()),
    }
  }

  pub fn sref(self) -> Type {
    match self {
      Type::Reg(gt) => Type::Reg(gt.sref()),
      Type::Stack(gt) => Type::Stack(gt.sref()),
      Type::Global(gt) => Type::Global(gt.sref()),
      Type::Const(gt) => Type::Const(gt.sref()),
    }
  }


  pub fn ptr_depth(self) -> usize {
    self.global_type().ptr_depth()
  }

  pub fn size(self, st: &HashMap<Symbol, StructDef>) -> usize {
    self.global_type().size(st)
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

impl LValue {
  pub fn sym(self) -> Symbol {
    match self {
      LValue::Sym(name) => {
        return name;
      }

      LValue::Index(name, index) => {
        return name.sym();
      }

      LValue::Dot(name, field) => {
        return name.sym();
      }
    }
  }

  pub fn type_of(&self, ts: &Types<Type>, st: &HashMap<Symbol, StructDef>) -> Type {
    match self {
      LValue::Sym(name) => {
        return *ts.get(name).unwrap_or(&Type::Reg(GlobalType::Word(0)));
      }

      LValue::Index(ll, index) => {
        return ll.type_of(ts,st).deref();
      }

      LValue::Dot(ll, field) => {
        let t = ll.type_of(ts,st);
        let flgt = t.global_type().getfield(*field, st).gtype;
        match t {
          Type::Reg(_) => Type::Reg(flgt),
          Type::Stack(_) => Type::Stack(flgt),
          Type::Global(_) => Type::Global(flgt),
          Type::Const(_) => Type::Const(flgt),
        }
      }
    }
  }

  pub fn into_symloc(self, ts: &Types<Type>, st: &HashMap<Symbol, StructDef>) -> SymLoc {
    match self { 
      LValue::Sym(name) => {
        SymLoc(name, ts.get(&name).unwrap().global_type(), 0)
      }

      LValue::Index(name, index) => {
        panic!("lowering failed")
      }

      LValue::Dot(lvalue, field) => {
        let SymLoc(name, _, offset) = lvalue.into_symloc(ts, st);
        match ts.get(&name).unwrap().global_type() {
          GlobalType::Word(0) => panic!("word has no fields"),
          GlobalType::Byte(0) => panic!("byte has no fields"),
          GlobalType::String(0) => panic!("string has no fields"),
          GlobalType::Struct(stname,0) => {
            let sdef = st.get(&stname).unwrap();
            let fdef = sdef.fields.get(&field).unwrap();
            return SymLoc(name, fdef.gtype, fdef.offset+offset);
          }
          _ => panic!("pointer has no fields")
        };
      }
    }
  }
}

impl ReturnType {
  pub fn join(self, other: ReturnType) -> Self {
    if self == other {
      return self;
    } else if self == ReturnType::Init {
      return other;
    } else if other == ReturnType::Init {
      return self;
    } else if self == ReturnType::Unknown || other == ReturnType::Unknown {
      return ReturnType::Unknown;
    } else {
      return ReturnType::Inconsistent;
    }
  }
  pub fn global_type(&self) -> GlobalType {
    match self {
      ReturnType::Init | ReturnType::Unknown | ReturnType::Inconsistent => GlobalType::Unknown,
      ReturnType::Consistent(a) if a.is_empty() => GlobalType::Unknown,
      ReturnType::Consistent(a) => a[0],
    }
  }
  pub fn global_types(&self) -> Vec<GlobalType> {
    match self {
      ReturnType::Init | ReturnType::Unknown | ReturnType::Inconsistent => vec![GlobalType::Unknown],
      ReturnType::Consistent(a) => a.clone(),
    }
  }
}

impl From<Type> for GlobalType {
  fn from(x: Type) -> GlobalType {
    return x.global_type();
  }
}

impl<T: Copy+Into<GlobalType>> From<Option<&T>> for GlobalType
where GlobalType: From<T> {
  fn from(x: Option<&T>) -> GlobalType {
    if let Some(y) = x {
      return GlobalType::from(*y);
    } else {
      return GlobalType::Unknown;
    }
  }
}

