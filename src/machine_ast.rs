use crate::ast::*;

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Register {
  Zero,
  RA,
  SP,
  GP,
  TP,
  T0,
  T1,
  T2,
  A0,
  A1,
  A2,
  A3,
  A4,
  A5,
  A6,
  A7,
  S0,
  S1,
  S2,
  S3,
  S4,
  S5,
  S6,
  S7,
  S8,
  S9,
  S10,
  S11,
  T3,
  T4,
  T5,
  T6
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Instruction {
  Label(Symbol),
  Add(Register, Register, Register),
  AddI(Register, Register, i16),
  And(Register, Register, Register),
  AndI(Register, Register, i16),
  AUIPC(Register, i32),
  BEq(Register, Register, Symbol),
  BGe(Register, Register, Symbol),
  BGeU(Register, Register, Symbol),
  BLt(Register, Register, Symbol),
  BLtU(Register, Register, Symbol),
  BNe(Register, Register, Symbol),
  Div(Register, Register, Register),
  DivU(Register, Register, Register),
  ECall,
  JAL(Register, Symbol),
  JALR(Register, Register, i16),
  LA(Register, Symbol, i16),
  LUI(Register, u32),
  LB(Register, Register, i16),
  LH(Register, Register, i16),
  LW(Register, Register, i16),
  Mul(Register, Register, Register),
  Mulh(Register, Register, Register),
  Mulhsu(Register, Register, Register),
  Mulhu(Register, Register, Register),
  Or(Register, Register, Register),
  OrI(Register, Register, i16),
  Rem(Register, Register, Register),
  RemU(Register, Register, Register),
  SB(Register, Register, i16),
  SH(Register, Register, i16),
  SW(Register, Register, i16),
  SLL(Register, Register, Register),
  SLLI(Register, Register, u8),
  SLT(Register, Register, Register),
  SLTI(Register, Register, i16),
  SLTIU(Register, Register, u16),
  SLTU(Register, Register, Register),
  SRA(Register, Register, Register),
  SRAI(Register, Register, u8),
  SRL(Register, Register, Register),
  SRLI(Register, Register, u8),
  Sub(Register, Register, Register),
  XOr(Register, Register, Register),
  XOrI(Register, Register, i16),
  Blank,
  BRK,
}

#[derive(Clone,Debug,PartialEq)]
pub enum Directive {
  Word(Symbol, Vec<i32>),
  Byte(Symbol, Vec<i8>),
  String(Symbol, String),
}

impl Register {
  pub fn number(self) -> usize {
    use Register::*;
    match self {
      Zero => 0,
      RA => 1,
      SP => 2,
      GP => 3,
      TP => 4,
      T0 => 5,
      T1 => 6,
      T2 => 7,
      S0 => 8,
      S1 => 9,
      A0 => 10,
      A1 => 11,
      A2 => 12,
      A3 => 13,
      A4 => 14,
      A5 => 15,
      A6 => 16,
      A7 => 17,
      S2 => 18,
      S3 => 19,
      S4 => 20,
      S5 => 21,
      S6 => 22,
      S7 => 23,
      S8 => 24,
      S9 => 25,
      S10 => 26,
      S11 => 27,
      T3 => 28,
      T4 => 29,
      T5 => 30,
      T6 => 31 
    }
  }
}

impl Instruction {
  pub fn lx(gtype: GlobalType, rs1: Register, rs2: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::LW(rs1, rs2, imm),
      GlobalType::Byte(n) => Instruction::LB(rs1, rs2, imm),
      GlobalType::String(n) => Instruction::LB(rs1, rs2, imm),
      GlobalType::Struct(name,n) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn alx(gtype: GlobalType, rs1: Register, rs2: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::LW(rs1, rs2, 4*imm),
      GlobalType::Byte(n) => Instruction::LB(rs1, rs2, imm),
      GlobalType::String(n) => Instruction::LB(rs1, rs2, imm),
      GlobalType::Struct(name,n) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn sx(gtype: GlobalType, rs1: Register, rs2: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::SW(rs1, rs2, imm),
      GlobalType::Byte(0..=1) => Instruction::SB(rs1, rs2, imm),
      GlobalType::Byte(n) => Instruction::SW(rs1, rs2, imm),
      GlobalType::String(0) => Instruction::SB(rs1, rs2, imm),
      GlobalType::String(n) => Instruction::SW(rs1, rs2, imm),
      GlobalType::Struct(name,n) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn asx(gtype: GlobalType, rs1: Register, rs2: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::SW(rs1, rs2, 4*imm),
      GlobalType::Byte(0..=1) => Instruction::SB(rs1, rs2, 4*imm),
      GlobalType::Byte(n) => Instruction::SW(rs1, rs2, imm),
      GlobalType::String(0) => Instruction::SB(rs1, rs2, 4*imm),
      GlobalType::String(n) => Instruction::SB(rs1, rs2, imm),
      GlobalType::Struct(name,0) => panic!("lowering failed"),
      GlobalType::Struct(name,n) => Instruction::SW(rs1, rs2, imm),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn ix(gtype: GlobalType, rd: Register, rs: Register) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::Byte(0..=1) => Instruction::AddI(rd, rs, 0),
      GlobalType::Byte(n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::String(0) => Instruction::AddI(rd, rs, 0),
      GlobalType::String(n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::Struct(name,0) => panic!("lowering failed"),
      GlobalType::Struct(name,n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::Closure(name,0) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::Function(name,0) => panic!("lowering failed"),
      GlobalType::Function(name,n) => Instruction::SLLI(rd, rs, 2),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn ixi(gtype: GlobalType, rd: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::AddI(rd, Register::Zero, 4*imm),
      GlobalType::Byte(n) => Instruction::AddI(rd, Register::Zero, imm),
      GlobalType::String(n) => Instruction::AddI(rd, Register::Zero, imm),
      GlobalType::Struct(name,n) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }

  pub fn aref(gtype: GlobalType, rd: Register, rs: Register, imm: i16) -> Instruction {
    match gtype {
      GlobalType::Word(n) => Instruction::AddI(rd, rs, 4*imm),
      GlobalType::Byte(n) => Instruction::AddI(rd, rs, imm),
      GlobalType::String(n) => Instruction::AddI(rd, rs, imm),
      GlobalType::Struct(name,n) => panic!("lowering failed"),
      GlobalType::Closure(name,n) => panic!("lowering failed"),
      GlobalType::Function(name,n) => panic!("lowering failed"),
      GlobalType::Unknown => panic!("lowering failed"),
    }
  }
}

