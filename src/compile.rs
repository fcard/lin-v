use crate::parser::*;
use crate::ast::*;
use crate::simplify::*;
use crate::machine_ast::*;
use crate::saved::*;
use crate::struct_size::*;
use crate::consts::*;
use crate::optimize::*;
use crate::scope::*;
use crate::check_undefined::*;
use crate::return_type::*;
use crate::type_inference::*;
use crate::Opts;
use std::collections::{HashMap, HashSet};
use std::path::{PathBuf, absolute};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
  Var(SymLoc, Var),
  VarIndex(SymLoc, SimpleIndex, Var),
  VarRefField(SymLoc, i16, GlobalType, Var),
  VarRefRefField(SymLoc, i16, GlobalType, Var),
  Immediate(i16),
  Word(i32)
}

impl Var {
  fn global_type(self) -> GlobalType {
    match self {
      Var::LocalReg(_, gt) => gt,
      Var::LocalStack(_, gt) => gt,
      Var::Global(gt) => gt,
      Var::Const(_,gt) => gt,
      Var::Function(_) => panic!("cannot get type of function"),
    }
  }

  fn ptr_depth(self) -> usize {
    return self.global_type().ptr_depth();
  }

  fn requires_register_to_load(self) -> bool {
    match self {
      Var::LocalReg(_,_) => false,
      Var::LocalStack(_,_) => true,
      Var::Global(_) => true,
      Var::Const(EvaluatedConstValue::Word(0),_) => false,
      Var::Const(EvaluatedConstValue::Byte(0),_) => false,
      Var::Const(_,_) => true,
      Var::Function(_) => true,
    }
  }
}

impl Value {
  fn from_expr(expr: Expr, ls: &mut LowerState) -> Self {
    match expr {
      Expr::Word(w) => Value::from_word(w),
      Expr::Loc(symloc @ SymLoc(name, _, _)) => {
        let px = ls.variables.get(&name).unwrap();
        Value::Var(symloc,*px)
      }
      Expr::LocIndex(symloc @ SymLoc(name, _, _), index) => {
        let px = ls.variables.get(&name).unwrap();
        Value::VarIndex(symloc, index, *px)
      }
      Expr::RefField(symloc @ SymLoc(name, _, _), offset, t) => {
        let px = ls.variables.get(&name).unwrap();
        Value::VarRefField(symloc, offset, t, *px)
      }
      Expr::RefRefField(symloc @ SymLoc(name, _, _), offset, t) => {
        let px = ls.variables.get(&name).unwrap();
        Value::VarRefRefField(symloc, offset, t, *px)
      }
      a => panic!("lowering failed: {:?}", a)
    }
  }

  fn from_simple_index(sindex: SimpleIndex, ls: &LowerState) -> Self {
    match sindex {
      SimpleIndex::Immediate(imm) => Value::Immediate(imm),
      SimpleIndex::Word(w) => Value::Word(w),
      SimpleIndex::Loc(SymLoc(index, it, io)) => {
        let ix = ls.variables.get(&index).cloned().unwrap();
        Value::Var(SymLoc(index,it,io), ix)
      }
    }
  }


  fn from_word(w: Word) -> Self {
    match w {
      Word::Unsigned(n) => {
        if n < 2048 {
          return Value::Immediate(n as i16);
        } else if n < 2147483648 {
          return Value::Word(n as i32);
        } else {
          return Value::Word(((n as i64) - 4294967295) as i32);
        }
      }
      Word::Signed(n) => {
        if n < 2048 && n >= -2048 {
          return Value::Immediate(n as i16);
        } else {
          return Value::Word(n);
        }
      }
    }
  }

  fn requires_register_to_load(self) -> bool {
    match self {
      Value::Var(_, var) => var.requires_register_to_load(),
      Value::Word(0) => false,
      Value::Immediate(0) => false,
      _ => true,
    }
  }

  fn into_register(self, r: Option<Register>, result: &mut Instructions, ls: &LowerState) -> Register {
    match self {
      Value::Var(SymLoc(_,_,0), Var::LocalReg(rt,_)) => { return rt; },
      Value::Var(SymLoc(_,_,n), Var::LocalReg(rt,_)) => todo!(),
      Value::Var(SymLoc(_,t,n), Var::LocalStack(s,_)) => {
        match r {
          Some(reg) => {
            if t.size(&ls.structs) == 1 {
              result.push(Instruction::LB(reg, Register::SP, s+n));
            } else {
              result.push(Instruction::LW(reg, Register::SP, s+n));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Var(SymLoc(name,t,n), Var::Global(_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name, 0));
            if t.size(&ls.structs) == 1 {
              result.push(Instruction::LB(reg, reg, n));
            } else if t.ptr_depth() == 0 {
              result.push(Instruction::LW(reg, reg, n));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarIndex(SymLoc(name,t,n), SimpleIndex::Immediate(index), v) => {
        match r {
          Some(reg) => {
            match v {
              Var::LocalReg(rt,_) => {
                if t.size(&ls.structs) == 1 {
                  result.push(Instruction::LB(reg, rt, index));
                } else {
                  result.push(Instruction::LW(reg, rt, 4*index));
                }
              }
              Var::LocalStack(s,_) => {
                result.push(Instruction::LW(reg, Register::SP, s+n));
                if t.size(&ls.structs) == 1 {
                  result.push(Instruction::LB(reg, reg, index));
                } else {
                  result.push(Instruction::LW(reg, reg, 4*index));
                }
              }
              Var::Global(_) => {
                result.push(Instruction::LA(reg, name, n));
                if t.size(&ls.structs) == 1 {
                  result.push(Instruction::LB(reg, reg, index));
                } else {
                  result.push(Instruction::LW(reg, reg, 4*index));
                }
              }
              _ => todo!()
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Word(0),_)) => {
        return Register::Zero;
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Byte(0),_)) => {
        return Register::Zero;
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Word(w),_)) => {
        return Value::Word(w).into_register(r, result, &ls);
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Byte(b),_)) => {
        return Value::Immediate(b as i16).into_register(r, result, &ls);
      }

      Value::Var(_, Var::Function(Symbol(0))) => {
        panic!("Untyped function cannot be referenced");
      }

      Value::Var(_, Var::Function(name)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name, 0));
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarRefField(SymLoc(name,gt,offset), poff, pt, Var::LocalReg(rt,_)) => {
        match r {
          Some(reg) => {
            if pt.size(&ls.structs) == 1 {
              result.push(Instruction::LB(reg, rt, poff));
            } else {
              result.push(Instruction::LW(reg, rt, poff));
            }
            return reg;
          }
          None => unreachable!()
        }
      },

      Value::VarRefRefField(SymLoc(name,gt,offset), poff, pt, Var::LocalReg(rt,_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::AddI(reg, rt, poff));
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarRefField(SymLoc(name,gt,offset), poff, pt, Var::LocalStack(s,_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LW(reg, Register::SP, s+offset));
            if pt.size(&ls.structs) == 1 {
              result.push(Instruction::LB(reg, reg, poff));
            } else {
              result.push(Instruction::LW(reg, reg, poff));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarRefRefField(SymLoc(name,gt,offset), poff, pt, Var::LocalStack(s,_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LW(reg, Register::SP, s+offset));
            result.push(Instruction::AddI(reg, reg, poff));
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarRefField(SymLoc(name,gt,offset), poff, pt, Var::Global(_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name, offset));
            result.push(Instruction::LW(reg, reg, 0));
            if pt.size(&ls.structs) == 1 {
              result.push(Instruction::LB(reg, reg, poff));
            } else {
              result.push(Instruction::LW(reg, reg, poff));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::VarRefRefField(SymLoc(name,gt,offset), poff, pt, Var::Global(_)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name, offset));
            result.push(Instruction::LW(reg, reg, 0));
            result.push(Instruction::AddI(reg, reg, poff));
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Immediate(0) => {
        return Register::Zero;
      }

      Value::Word(0) => {
        return Register::Zero;
      }

      Value::Immediate(imm) => {
        match r {
          Some(reg) => {
            result.push(Instruction::AddI(reg, Register::Zero, imm));
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Word(w) => {
        match r {
          Some(reg) => {
            let mut wl = (w & 0x00000fff) as i16;
            let mut wh = ((w >> 12) as u32) & 0x000fffff;
            if wl > 2047 {
              wh += 1;
              wl = ((wl as u16) | 0xf000) as i16;
            }
            if wh == 0 {
              result.push(Instruction::AddI(reg, Register::Zero, wl));
            } else if wl == 0 {
              result.push(Instruction::LUI(reg, wh as u32));
            } else {
              result.push(Instruction::LUI(reg, wh as u32));
              result.push(Instruction::AddI(reg, reg, wl));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      a => panic!("unimplemented value: {:?}", a)
    }
  }
}

#[derive(Clone, Debug, PartialEq)]
struct LowerState {
  variables: Scope,
  temp_registers: Vec<Register>,
  saved_registers: Vec<Register>,
  end_label: Symbol,
  symbol_n: usize,
  max_reg: usize,
  reg_n: usize,
  saved: HashMap<Symbol, bool>,
  stack: Stack,
  stack_size: usize,
  spill: usize,
  structs: HashMap<Symbol, StructDef>,
  opts: Opts,
  nargs_required: HashSet<Symbol>,
}

#[derive(Clone, Debug)]
struct Instructions {
  down: Vec<InstructionsDown>,
}

#[derive(Clone, Debug)]
enum InstructionsDown {
  Single(Instruction),
  Multiple(Box<Instructions>),
}

impl Instructions {
  fn new() -> Self {
    return Instructions {
      down: Vec::new(),
    };
  }

  fn is_empty(&self) -> bool {
    return self.down.is_empty(); 
  }

  fn push(&mut self, ix: Instruction) {
    self.down.push(InstructionsDown::Single(ix));
  }

  fn append(&mut self, ixs: Instructions) {
    self.down.push(InstructionsDown::Multiple(Box::new(ixs)));
  }
}

#[derive(Clone, Debug)]
struct InstructionIter {
  ax: std::vec::IntoIter<InstructionsDown>,
  px: Option<Box<InstructionIter>>,
}

impl IntoIterator for Instructions {
  type Item = Instruction;
  type IntoIter = InstructionIter;

  fn into_iter(self) -> Self::IntoIter {
    let rxs = self.down.into_iter();
    InstructionIter {
      ax: rxs,
      px: None,
    }
  }
}

impl Iterator for InstructionIter {
  type Item = Instruction;

  fn next(&mut self) -> Option<Self::Item> {
    if let Some(p) = &mut self.px {
      if let Some(ix) = p.next() {
        return Some(ix);
      } else if let Some(ixd) = self.ax.next() {
        match ixd {
          InstructionsDown::Single(ix) => {
            return Some(ix);
          }
          InstructionsDown::Multiple(ixs) => {
            self.px = Some(Box::new(ixs.into_iter()));
            return self.next();
          }
        }
      } else {
        return None;
      }
    } else {
      if let Some(ixd) = self.ax.next() {
        match ixd {
          InstructionsDown::Single(ix) => {
            return Some(ix);
          }
          InstructionsDown::Multiple(ixs) => {
            self.px = Some(Box::new(ixs.into_iter()));
            return self.next();
          }
        }
      } else {
        return None;
      }
    }
  }
}

impl LowerState {
  fn new(variables: Scope, temp_registers: Vec<Register>,
         saved_registers: Vec<Register>, end_label: Symbol,
         symbol_n: usize, max_reg: usize, reg_n: usize,
         saved: HashMap<Symbol,bool>, stack: Stack,
         spill: usize, stack_size: usize, structs: HashMap<Symbol,StructDef>,
         opts: &Opts, nargs_required: HashSet<Symbol>) -> Self {
    return LowerState {
      variables,
      temp_registers,
      saved_registers,
      end_label,
      symbol_n,
      max_reg,
      reg_n,
      saved,
      spill,
      stack,
      stack_size,
      structs,
      opts: opts.clone(),
      nargs_required,
    };
  }

  fn update(&mut self, ls: LowerState) {
    self.symbol_n = ls.symbol_n;
    self.reg_n = ls.reg_n;
    self.max_reg = ls.max_reg;
    self.variables = ls.variables;
    self.stack = ls.stack;
    if ls.spill > self.spill {
      self.spill = ls.spill;
    }
  }

  fn peek_register(&mut self) -> Option<Register> {
    if let Some(register) = self.temp_registers.last() {
      return Some(register.clone());
    } else {
      return None;
    }
  }

  fn peek2_register(&mut self) -> Option<(Register,Register)> {
    if self.temp_registers.len() < 2 {
      return None;
    } else if let (Some(r0), Some(r1)) = (self.temp_registers.last(), self.temp_registers.get(self.temp_registers.len()-2)) {
      return Some((r0.clone(), r1.clone()));
    } else {
      return None;
    }
  }

  fn push_register(&mut self, sym: Symbol, reg: Register) {
    use Register::*;
    match reg {
      T0|T1|T2|T3|T4|T5|T6 => self.temp_registers.push(reg),
      A0|A1|A2|A3|A4|A5|A6|A7 => {},
      S0|S1|S2|S3|S4|S5|S6|S7|S8|S9|S10|S11 => {
        self.saved_registers.push(reg);
        if !self.saved.contains_key(&sym) {
          self.reg_n -= 1;
        }
      }
      _ => panic!("invalid register in unlet")
    }
  }

  fn pop_register(&mut self, mut saved: bool) -> Option<Register> {
    if !saved && self.temp_registers.is_empty() {
      saved = true;
      self.reg_n += 1;
      if self.reg_n > self.max_reg {
        self.max_reg = self.reg_n;
      }
    }
    if let Some(register) = if saved {self.saved_registers.pop()} else {self.temp_registers.pop()} {
      return Some(register);
    } else {
      return None;
    }
  }

  fn with_register<F>(&mut self, inst: &mut Instructions, fun: F)
  where F: FnOnce(&mut Instructions, Register, &Self) {
    if let Some(rt) = self.peek_register() {
      fun(inst, rt, &self);
    } else {
      if self.spill == 0 {
        self.spill = 1;
      }
      let k = self.stack_size as i16;
      inst.push(Instruction::SW(Register::T0, Register::SP, k));
      fun(inst, Register::T0, &self);
      inst.push(Instruction::LW(Register::T0, Register::SP, k));
    }
  }

  fn with2_register<F>(&mut self, inst: &mut Instructions, fun: F)
  where F: FnOnce(&mut Instructions, Register, Register, &Self) {
    if let Some((rt1,rt2)) = self.peek2_register() {
      fun(inst, rt1, rt2, &self);
    } else {
      self.spill = 2;
      let k = self.stack_size as i16;
      inst.push(Instruction::SW(Register::T0, Register::SP, k));
      inst.push(Instruction::SW(Register::T1, Register::SP, k+4));
      fun(inst, Register::T0, Register::T1, &self);
      inst.push(Instruction::LW(Register::T0, Register::SP, k));
      inst.push(Instruction::LW(Register::T1, Register::SP, k+4));
    }
  }
}

pub fn compile(src: &str, path: &str, stdlib: &HashMap<String, String>, opt: &Opts) -> String {
  let mut result = Vec::new();
  let (data, text, main, _, _) = lower(src, path, stdlib, opt);
  if !data.is_empty() {
    result.push(String::from(".data"));
  }
  for dt in data {
    match dt {
      Directive::Word(Symbol(n), words) => {
        let ws: String = words.iter().map(|x| x.to_string()).collect::<Vec<String>>().join(", ");
        result.push(format!("linv.label{}: .word {}", n, ws));
      }
      Directive::Byte(Symbol(n), bytes) => {
        let bs: String = bytes.iter().map(|x| x.to_string()).collect::<Vec<String>>().join(", ");
        result.push(format!("linv.label{}: .byte {}", n, bs));
      }
      Directive::String(Symbol(n), string) => {
        result.push(format!("linv.label{}: .string {:?}", n, string));
      }
    }
  }
  result.push(String::from(".text"));
  result.push(String::from("start:"));
  result.push(format!("  jal ra, linv.label{}", main.0));
  result.push(String::from("  addi a7, zero, 10"));
  result.push(String::from("  ecall"));
  for tx in optimize(text) {
    let cr = compile_reg;
    match tx {
      Instruction::Blank => {}
      Instruction::BRK => {
        result.push(format!("  brk"));
      }
      Instruction::Label(Symbol(n)) => {
        result.push(format!("linv.label{}:", n));
      }
      Instruction::Add(rd, rs1, rs2) => {
        result.push(format!("  add {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::AddI(rd, rs, w) => {
        result.push(format!("  addi {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::And(rd, rs1, rs2) => {
        result.push(format!("  and {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::AndI(rd, rs, w) => {
        result.push(format!("  andi {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::AUIPC(rd, w) => {
        result.push(format!("  auipc {}, {}", cr(rd), w));
      }
      Instruction::BEq(rs1, rs2, Symbol(n)) => {
        result.push(format!("  beq {}, {}, linv.label{}", cr(rs1), cr(rs2), n));
      }
      Instruction::BNe(rs1, rs2, Symbol(n)) => {
        result.push(format!("  bne {}, {}, linv.label{}", cr(rs1), cr(rs2), n));
      }
      Instruction::BLt(rs1, rs2, Symbol(n)) => {
        result.push(format!("  blt {}, {}, linv.label{}", cr(rs1), cr(rs2), n));
      }
      Instruction::BGe(rs1, rs2, Symbol(n)) => {
        result.push(format!("  bge {}, {}, linv.label{}", cr(rs1), cr(rs2), n));
      }
      Instruction::Div(rd, rs1, rs2) => {
        result.push(format!("  div {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::ECall=> {
        result.push(format!("  ecall"));
      }
      Instruction::JAL(rd, Symbol(n)) => {
        result.push(format!("  jal {}, linv.label{}", cr(rd), n));
      }
      Instruction::JALR(rd, rs, w) => {
        result.push(format!("  jalr {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::LA(rd, Symbol(n), 0) => {
        result.push(format!("  la {}, linv.label{}", cr(rd), n));
      }
      Instruction::LA(rd, Symbol(n), offset) => {
        result.push(format!("  la {}, linv.label{}+{}", cr(rd), n, offset));
      }
      Instruction::LUI(rd, w) => {
        result.push(format!("  lui {}, {}", cr(rd), w));
      }
      Instruction::LB(rd, rs, w) => {
        result.push(format!("  lb {}, {}({})", cr(rd), w, cr(rs)));
      }
      Instruction::LW(rd, rs, w) => {
        result.push(format!("  lw {}, {}({})", cr(rd), w, cr(rs)));
      }
      Instruction::Mul(rd, rs1, rs2) => {
        result.push(format!("  mul {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::Or(rd, rs1, rs2) => {
        result.push(format!("  or {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::OrI(rd, rs, w) => {
        result.push(format!("  ori {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::Rem(rd, rs1, rs2) => {
        result.push(format!("  rem {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::SB(rd, rs, w) => {
        result.push(format!("  sb {}, {}({})", cr(rd), w, cr(rs)));
      }
      Instruction::SW(rd, rs, w) => {
        result.push(format!("  sw {}, {}({})", cr(rd), w, cr(rs)));
      }
      Instruction::SLL(rd, rs1, rs2) => {
        result.push(format!("  sll {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::SLLI(rd, rs, w) => {
        result.push(format!("  slli {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::SLT(rd, rs1, rs2) => {
        result.push(format!("  slt {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::SLTI(rd, rs, w) => {
        result.push(format!("  slti {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::SRA(rd, rs1, rs2) => {
        result.push(format!("  sra {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::SRAI(rd, rs, w) => {
        result.push(format!("  srai {}, {}, {}", cr(rd), cr(rs), w));
      }
      Instruction::Sub(rd, rs1, rs2) => {
        result.push(format!("  sub {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::XOr(rd, rs1, rs2) => {
        result.push(format!("  xor {}, {}, {}", cr(rd), cr(rs1), cr(rs2)));
      }
      Instruction::XOrI(rd, rs, w) => {
        result.push(format!("  xori {}, {}, {}", cr(rd), cr(rs), w));
      }
      _ => todo!()
    }
  }
  return result.join("\n");
}

fn compile_reg(reg: Register) -> &'static str {
  use Register::*;
  match reg {
    Zero => "zero",
    RA => "ra",
    SP => "sp",
    GP => "gp",
    TP => "tp",
    A0 => "a0",
    A1 => "a1",
    A2 => "a2",
    A3 => "a3",
    A4 => "a4",
    A5 => "a5",
    A6 => "a6",
    A7 => "a7",
    T0 => "t0",
    T1 => "t1",
    T2 => "t2",
    T3 => "t3",
    T4 => "t4",
    T5 => "t5",
    T6 => "t6",
    S0 => "s0",
    S1 => "s1",
    S2 => "s2",
    S3 => "s3",
    S4 => "s4",
    S5 => "s5",
    S6 => "s6",
    S7 => "s7",
    S8 => "s8",
    S9 => "s9",
    S10 => "s10",
    S11 => "s11",
  }
}

pub fn lower(src: &str, path: &str, stdlib: &HashMap<String, String>, opt: &Opts) -> (Vec<Directive>, Vec<Instruction>, Symbol, HashMap<Symbol,String>, Vec<Vec<u8>>) {
  use Register::*;
  let (mut ast, symbol_map) = parse(src, absolute(path).unwrap(), stdlib, opt).unwrap(); 
  find_struct_sizes(&mut ast);
  eval_consts(&mut ast);
  let names = check_undefined(&ast, &symbol_map, opt);
  find_return_types(&mut ast);
  ast = infer_types(ast);
  let main = symbol_map.get("main").expect("cannot find main function");
  let (mut ast, mut symbol_n) = simplify(ast, symbol_map.len());
  let mut instructions = Instructions::new();

  find_saved(&mut ast);

  let data = ast.data;
  let text = ast.text;  
  let consts = ast.consts;  
  let structs = ast.structs;

  let mut data_res = Vec::new();

  let mut variables = Scope::new();
  let temp_registers = vec![T6, T5, T4, T3, T2, T1, T0];
  let saved_registers = vec![S11, S10, S9, S8, S7, S6, S5, S4, S3, S2, S1, S0]; 

  for global_def in data {
    let name = global_def.name;

    variables.insert(name, Var::Global(global_def.gtype));

    match global_def.value {
      GlobalValue::Word(words) => {
        let mut ws = Vec::new();
        for w in words {
          match w {
            Word::Signed(i) => ws.push(i),
            Word::Unsigned(i) => ws.push(i as i32),
          }
        }
        data_res.push(Directive::Word(name, ws));
      }
      GlobalValue::Byte(bytes) => {
        let mut bs = Vec::new();
        for b in bytes {
          match b {
            Byte::Signed(i) => bs.push(i),
            Byte::Unsigned(i) => bs.push(i8::try_from(i).unwrap()),
          }
        }
        data_res.push(Directive::Byte(name, bs));
      }
      GlobalValue::String(string) => {
        data_res.push(Directive::String(name, string));
      }
    }
  }

  for const_def in consts {
    variables.insert(const_def.name, Var::Const(const_def.value.evaluated(), const_def.ctype));
  }

  let mut nargs_required = HashSet::new();
  nargs_required.insert(Symbol(0));

  for function in &text {
    variables.insert(function.name, Var::Function(function.name));
    if function.nargs_required {
      nargs_required.insert(function.name);
    }
  }

  for function in text {
    let mut vars = variables.clone();
    let treg = temp_registers.clone();
    let mut sreg = saved_registers.clone();
    let name = function.name;
    let args = function.args;
    let body = function.body;
    let mut areg;
    if opt.nargs && function.nargs_required {
      areg = vec![A6,A5,A4,A3,A2,A1,A0];
    } else {
      areg = vec![A7,A6,A5,A4,A3,A2,A1,A0];
    }
    let saved = function.saved.clone();
    let mut stack = function.stack.clone();
    let end = Symbol(symbol_n);
     
    stack.restart_scope();

    let mut saved_args = Instructions::new();
    for TypedSymbol(typ,arg) in args {
      let ax = areg.pop().unwrap();
      if saved.get(&arg).cloned().unwrap_or(false) {
        let sx = sreg.pop().unwrap();
        vars.insert(arg, Var::LocalReg(sx,typ.global_type()));
        saved_args.push(Instruction::Add(sx, ax, Zero));
      } else {
        vars.insert(arg, Var::LocalReg(ax,typ.global_type()));
      }
    }

    if opt.nargs && function.nargs_required {
      if saved.get(&ast.nargs).cloned().unwrap_or(false) {
        let sx = sreg.pop().unwrap();
        vars.insert(ast.nargs, Var::LocalReg(sx, GlobalType::Word(0)));
        saved_args.push(Instruction::Add(sx, A7, Zero));
      } else {
        vars.insert(ast.nargs, Var::LocalReg(A7, GlobalType::Word(0)));
      }
    }
    let mut ls = LowerState::new(vars, treg, sreg, end, symbol_n+1, 0, 0, saved, stack, 0, function.stack_size, structs.clone(), opt, nargs_required.clone());
    let lbody = lower_body(&mut ls, body);
    symbol_n = ls.symbol_n;
    instructions.push(Instruction::Label(name));
    let n = function.saved.len() + ls.max_reg;
    let mut k = (function.stack_size + ls.spill*4) as i16;
    if k % 4 != 0 {
      k += 4 - (k % 4);
    }
    instructions.push(Instruction::AddI(SP, SP, -k - i16::try_from(4 * (n+1)).unwrap()));
    instructions.push(Instruction::SW(RA, SP, k));
    for i in 0..n {
      let sx = saved_registers[11-i];
      instructions.push(Instruction::SW(sx, SP, k + i16::try_from(4 * (i+1)).unwrap()));
    }
    instructions.append(saved_args);
    instructions.append(lbody);
    instructions.push(Instruction::Label(end));
    instructions.push(Instruction::LW(RA, SP, k));
    for i in 0..n {
      let sx = saved_registers[11-i];
      instructions.push(Instruction::LW(sx, SP, k + i16::try_from(4 * (i+1)).unwrap()));
    }
    instructions.push(Instruction::AddI(SP, SP, k + i16::try_from(4 * (n+1)).unwrap()));
    instructions.push(Instruction::JALR(Zero, RA, 0));
  }

  return (data_res, instructions.into_iter().collect(), Symbol(*main), names, ast.sounds);
}

fn lower_body(ls: &mut LowerState, ast: Vec<Statement>) -> Instructions {
  let mut result = Instructions::new();
  for stmt in ast {
    match stmt {
      Statement::Block(s) => {
        let p = lower_body(ls, s);
        result.append(p);
      }

      Statement::If(condition, body, elsc) => {
        let elabel = Symbol(ls.symbol_n);
        ls.symbol_n += 1;

        let b = lower_boolean_expr(ls, condition, elabel);
        let p = lower_body(ls, body);
        let q = lower_body(ls, elsc);
      
        result.append(b.prefix);
        result.append(b.branch);
        result.append(b.bstart);
        result.append(p);
        if !q.is_empty() {
          let klabel = Symbol(ls.symbol_n);
          ls.symbol_n += 1;
          result.push(Instruction::JAL(Register::Zero, klabel));
          result.push(Instruction::Label(elabel));
          result.append(q);
          result.push(Instruction::Label(klabel));
        } else {
          result.push(Instruction::Label(elabel));
        }
        result.append(b.suffix);
      }

      Statement::LetTempArray(name, Type::Stack(gt), size) => {
        let n = ls.stack.get(&name).cloned().unwrap();
        let gtp = gt.sref();
        ls.variables.insert(name, Var::LocalStack(n as i16, gtp));
        ls.with_register(&mut result, |r,rt,ls| {
          r.push(Instruction::AddI(rt, Register::SP, (n as i16) + 4));
          r.push(Instruction::SW(rt, Register::SP, n as i16));
        });
      }

      Statement::LetTemp(name, Type::Stack(gt)) => {
        let n = ls.stack.get(&name).unwrap();
        ls.variables.insert(name, Var::LocalStack(*n as i16, gt));
      }

      Statement::LetTemp(name, Type::Reg(gt)) => {
        if let Some(reg) = ls.pop_register(ls.saved.contains_key(&name)) {
          ls.variables.insert(name, Var::LocalReg(reg, gt));
        } else {
          panic!("all registers used up!");
        }
      }

      Statement::Unlet(name) => {
        match ls.variables.remove(&name) {
          Some(Var::LocalReg(reg,_)) => {
            ls.push_register(name, reg);
          }
          _ => {}
        }
      }

      Statement::AssignmentRefField(SymLoc(name,t,offset), foff, ft, value) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vvx = Value::from_expr(value, ls);

        match nx {
          Var::LocalReg(rd, _) => {
            ls.with_register(&mut result, |r,rt,ls| {
              let rv = vvx.into_register(Some(rt), r, &ls);
              if ft.size(&ls.structs) == 1 {
                r.push(Instruction::SB(rv, rd, foff));
              } else {
                r.push(Instruction::SW(rv, rd, foff));
              }
            });
          }

          Var::LocalStack(s, _) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              let rv = vvx.into_register(Some(rt2), r, &ls);
              r.push(Instruction::LW(rt1, Register::SP, s+offset));
              if ft.size(&ls.structs) == 1 {
                r.push(Instruction::SB(rv, rt1, foff));
              } else {
                r.push(Instruction::SW(rv, rt1, foff));
              }
            });
          }

          Var::Global(_) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              let rv = vvx.into_register(Some(rt2), r, &ls);
              r.push(Instruction::LA(rt1, name, offset));
              r.push(Instruction::LW(rt1, rt1, 0));
              if ft.size(&ls.structs) == 1 {
                r.push(Instruction::SB(rv, rt1, foff));
              } else {
                r.push(Instruction::SW(rv, rt1, foff));
              }
            });
          }

          ax @ Var::Const(_,_) => {
            let vax = Value::Var(SymLoc(name,t,offset), ax);
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              let ra = vax.into_register(Some(rt1), r, &ls);
              let rv = vvx.into_register(Some(rt2), r, &ls);
              if ft.size(&ls.structs) == 1 {
                r.push(Instruction::SB(rv, ra, foff));
              } else {
                r.push(Instruction::SW(rv, ra, foff));
              }
            });
          }
          Var::Function(_) => {
            panic!("cannot set fields for function");
          }
        }
      }

      Statement::ArrayAssignmentLoc(SymLoc(name,t,offset), index, SymLoc(value,vt,vo)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();

        let vix = Value::from_simple_index(index, &ls);
        let vvx = Value::Var(SymLoc(value,vt,vo), vx);

        if t.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        let szt = t.deref().size(&ls.structs);

        match nx {
          Var::LocalReg(rd, _) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              let ri = vix.into_register(Some(rt1), r, &ls);
              let rv = vvx.into_register(Some(rt2), r, &ls);
              if szt != 1 {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rd, rt1));
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rd, ri));
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::LocalStack(s, _) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              r.push(Instruction::LW(rt2, Register::SP, s+offset));
              let ri = vix.into_register(Some(rt1), r, &ls);

              if szt != 1 {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
                let rv = vvx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
                let rv = vvx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::Global(_) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              r.push(Instruction::LA(rt2, name, offset));
              let ri = vix.into_register(Some(rt1), r, &ls);

              if szt != 1 {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
              }
              let rv = vvx.into_register(Some(rt2), r, &ls);
              if szt != 1 {
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          ax @ Var::Const(_,_) => {
            let vax = Value::Var(SymLoc(name,t,offset), ax);
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              let ra = vax.into_register(Some(rt2), r, &ls);
              let ri = vix.into_register(Some(rt1), r, &ls);

              if szt != 1 {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, ra, rt1));
                let rv = vvx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, ra, ri));
                let rv = vvx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }
          Var::Function(_) => {
            panic!("cannot index function");
          }
        }
      }

      Statement::ArrayToArraySubAssignmentLoc(SymLoc(array,at,ao), i, SymLoc(value,vt,vo)) => {
        let ax = ls.variables.get(&array).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();
        
        let Var::LocalReg(ra,_) = ax else { panic!("lowering failed"); };
        if let Var::LocalReg(rv,_) = vx {
          if at.deref().size(&ls.structs) == 1 {
            result.push(Instruction::SB(rv, ra, i as i16));
          } else {
            result.push(Instruction::SW(rv, ra, 4*(i as i16)));
          }
        } else {
          let sza = at.deref().size(&ls.structs);
          let vvx = Value::Var(SymLoc(value, vt, vo), vx);
          ls.with_register(&mut result, |r,rt,ls| {
            let rv = vvx.into_register(Some(rt), r, &ls);
            if sza == 1 {
              r.push(Instruction::SB(rv, ra, i as i16));
            } else {
              r.push(Instruction::SW(rv, ra, 4*(i as i16)));
            }
          });
        }
      }

      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::Loc(SymLoc(p,pt,po))) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let px = ls.variables.get(&p).cloned().unwrap();

        let vpx = Value::Var(SymLoc(p,pt,po), px);
        let szt = t.size(&ls.structs);

        match nx {
          Var::LocalReg(rd,_) => {
            let rv = vpx.into_register(Some(rd), &mut result, &ls);
            if rv != rd {
              result.push(Instruction::Add(rd, rv, Register::Zero));
            }
          }
          Var::Global(_) => {
            if vpx.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let rv = vpx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::LA(rt1, name, offset));
                if szt == 1 {
                  r.push(Instruction::SB(rv, rt1, 0));
                } else {
                  r.push(Instruction::SW(rv, rt1, 0));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt,ls| {
                let rv = vpx.into_register(None, r, &ls);
                r.push(Instruction::LA(rt, name, offset));
                if szt == 1 {
                  r.push(Instruction::SB(rv, rt, 0));
                } else {
                  r.push(Instruction::SW(rv, rt, 0));
                }
              });
            }
          }
          Var::LocalStack(s,_) => {
            if vpx.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt,ls| {
                let rv = vpx.into_register(Some(rt), r, &ls);
                if t.is_byte_type() {
                  r.push(Instruction::SB(rv, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rv, Register::SP, s));
                }
              });
            } else {
              let rv = vpx.into_register(None, &mut result, &ls);
              if t.is_byte_type() {
                result.push(Instruction::SB(rv, Register::SP, s));
              } else {
                result.push(Instruction::SW(rv, Register::SP, s));
              }
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::RefLoc(SymLoc(value,vt,vo))) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();

        match (nx, vx) {
          (Var::LocalReg(rd,_), Var::LocalReg(_,_)) => {
            panic!("cannot get reference to register");
          }

          (Var::LocalReg(rd,_), Var::LocalStack(s,_)) => {
            result.push(Instruction::AddI(rd, Register::SP, s+offset));
          }

          (Var::LocalReg(rd,_), Var::Global(_)) => {
            result.push(Instruction::LA(rd, value, vo));
          }

          (Var::Global(t), Var::LocalReg(_,_)) => {
            panic!("cannot get reference to register");
          }

          (Var::Global(_), Var::LocalStack(vs,_)) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              r.push(Instruction::LA(rt1, name, 0));
              r.push(Instruction::AddI(rt2, Register::SP, vs+vo));
              r.push(Instruction::SW(rt2, rt1, offset));
            });
          }
          (Var::Global(_), Var::Global(_)) => {
            ls.with2_register(&mut result, |r,rt1,rt2,ls| {
              r.push(Instruction::LA(rt1, name, 0));
              r.push(Instruction::LA(rt2, value, vo));
              r.push(Instruction::SW(rt2, rt1, offset));
            });
          }
          (Var::LocalStack(s,_), Var::LocalReg(rs,_)) => {
            panic!("cannot get reference to register");
          }
          (Var::LocalStack(s,_), Var::LocalStack(vs,_)) => {
            ls.with_register(&mut result, |r,rt,ls| {
              r.push(Instruction::AddI(rt, Register::SP, vs+vo));
              r.push(Instruction::SW(rt, Register::SP, s+offset));
            });
          }
          (Var::LocalStack(s,_), Var::Global(_)) => {
            ls.with_register(&mut result, |r,rt,ls| {
              r.push(Instruction::LA(rt, name, vo));
              r.push(Instruction::SW(rt, Register::SP, s+offset));
            });
          }
          _ => todo!()
        }
      }

      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::RefLocIndex(SymLoc(array,at,ao),index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        
        let vax = Value::Var(SymLoc(array,at,ao), ax);
        let vix = Value::from_simple_index(index, &ls);

        if ax.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        let sza = at.deref().size(&ls.structs) as i16;
        let szt = t.size(&ls.structs) as i16;

        match nx {
          Var::LocalReg(rd,_) => {
            if let Value::Immediate(imm) = vix {
              let ra = vax.into_register(Some(rd), &mut result, &ls);
              result.push(Instruction::AddI(rd, ra, sza*imm));

            } else if vax.requires_register_to_load() && vix.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra;
                let ri = vix.into_register(Some(rt), r, &ls);
                if sza == 1 {
                  ra = vax.into_register(Some(rd), r, &ls);
                  r.push(Instruction::Add(rd, ra, ri));
                } else if sza == 4 {
                  r.push(Instruction::SLLI(rt, ri, 2));
                  ra = vax.into_register(Some(rd), r, &ls);
                  r.push(Instruction::Add(rd, ra, rt));
                } else if sza == 8 {
                  r.push(Instruction::SLLI(rt, ri, 3));
                  ra = vax.into_register(Some(rd), r, &ls);
                  r.push(Instruction::Add(rd, ra, rt));
                } else {
                  r.push(Instruction::AddI(rd, Register::Zero, sza));
                  r.push(Instruction::Mul(rt, ri, rd));
                  ra = vax.into_register(Some(rd), r, &ls);
                  r.push(Instruction::Add(rd, ra, rt));
                }
              });
            } else {
              if sza > 4 {
                ls.with_register(&mut result, |r,rt,ls| {
                  let ra = vax.into_register(Some(rd), r, &ls);
                  let ri = vix.into_register(Some(rd), r, &ls);
                  if sza == 8 {
                    r.push(Instruction::SLLI(rt, ri, 3));
                  } else {
                    r.push(Instruction::AddI(rt, Register::Zero, sza));
                    r.push(Instruction::Mul(rt, rt, rd));
                  }
                  r.push(Instruction::Add(rd, ra, rt));
                });
              } else {
                let ra = vax.into_register(Some(rd), &mut result, &ls);
                let ri = vix.into_register(Some(rd), &mut result, &ls);
                result.push(Instruction::Add(rd, ra, ri));
                if sza == 4 {
                  result.push(Instruction::Add(rd, rd, ri));
                  result.push(Instruction::Add(rd, rd, ri));
                  result.push(Instruction::Add(rd, rd, ri));
                }
              }
            }
          }
          Var::LocalStack(s,_) => {
            if let Value::Immediate(imm) = vix {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra = vax.into_register(Some(rt), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt, ra, imm));
                } else {
                  r.push(Instruction::AddI(rt, ra, 4*imm));
                }
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            } else if (vax.requires_register_to_load() && vix.requires_register_to_load()) ||
               (!at.is_byte_pointer()) {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                let ri = vix.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::Add(rt1, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt1, ra, rt2));
                }
                if szt == 1 {
                  r.push(Instruction::SB(rt1, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt1, Register::SP, s+offset));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra = vax.into_register(Some(rt), r, &ls);
                let ri = vix.into_register(Some(rt), r, &ls);
                r.push(Instruction::Add(rt, ra, ri));
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            }
          }
          Var::Global(_) => {
            if let Value::Immediate(imm) = vix {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt1, ra, imm));
                } else {
                  r.push(Instruction::AddI(rt1, ra, 4*imm));
                }
                r.push(Instruction::LA(rt2, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt1, rt2, offset));
                } else {
                  r.push(Instruction::SW(rt1, rt2, offset));
                }
              });
            } else {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                let ri = vix.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::Add(rt1, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt1, ra, rt2));
                }
                r.push(Instruction::LA(rt2, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt1, rt2, offset));
                } else {
                  r.push(Instruction::SW(rt1, rt2, offset));
                }
              });
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::LocIndex(SymLoc(array,at,ao),sindex)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();

        let vax = Value::Var(SymLoc(array,at,ao), ax);
        let vix = Value::from_simple_index(sindex, &ls);

        let sza = at.deref().size(&ls.structs);
        let szt = t.size(&ls.structs);

        match nx {
          Var::LocalReg(rd,_) => {
            if let Value::Immediate(imm) = vix {
              let ra = vax.into_register(Some(rd), &mut result, &ls);
              if sza == 1 {
                result.push(Instruction::LB(rd, ra, imm));
              } else {
                result.push(Instruction::LW(rd, ra, 4*imm));
              }

            } else if vax.requires_register_to_load() && vix.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                let ri = vix.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt2, ri, 0));
                  r.push(Instruction::Add(rd, ra, rt2));
                  r.push(Instruction::LB(rd, rd, 0));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rd, ra, rt2));
                  r.push(Instruction::LW(rd, rd, 0));
                }
              });
            } else if vax.requires_register_to_load() || vix.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra = vax.into_register(Some(rt), r, &ls);
                let ri = vix.into_register(Some(rt), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rd, ri, 0));
                  r.push(Instruction::Add(rd, rd, ra));
                  r.push(Instruction::LB(rd, rd, 0));
                } else {
                  r.push(Instruction::SLLI(rd, ri, 2));
                  r.push(Instruction::Add(rd, rd, ra));
                  r.push(Instruction::LW(rd, rd, 0));
                }
              });
            } else {
              let ra = vax.into_register(None, &mut result, &ls);
              let ri = vix.into_register(None, &mut result, &ls);
              if sza == 1 {
                result.push(Instruction::AddI(rd, ri, 0));
                result.push(Instruction::Add(rd, rd, ra));
                result.push(Instruction::LB(rd, rd, 0));
              } else {
                result.push(Instruction::SLLI(rd, ri, 2));
                result.push(Instruction::Add(rd, rd, ra));
                result.push(Instruction::LW(rd, rd, 0));
              }
            }
          }
          Var::LocalStack(s,_) => {
            if let Value::Immediate(imm) = vix {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra = vax.into_register(Some(rt), r, &ls);
                if sza == 1 {
                  r.push(Instruction::LB(rt, ra, imm));
                } else {
                  r.push(Instruction::LW(rt, ra, 4*imm));
                }
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            } else if vax.requires_register_to_load() || vix.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                let ri = vix.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt2, ri, 0));
                  r.push(Instruction::Add(rt2, ra, rt2));
                  r.push(Instruction::LB(rt2, rt2, 0));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt2, ra, rt2));
                  r.push(Instruction::LW(rt2, rt2, 0));
                }
                if szt == 1 {
                  r.push(Instruction::SB(rt2, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt2, Register::SP, s+offset));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt,ls| {
                let ra = vax.into_register(None, r, &ls);
                let ri = vix.into_register(None, r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt, ri, 0));
                  r.push(Instruction::Add(rt, ra, rt));
                  r.push(Instruction::LB(rt, rt, 0));
                } else {
                  r.push(Instruction::SLLI(rt, ri, 2));
                  r.push(Instruction::Add(rt, ra, rt));
                  r.push(Instruction::LW(rt, rt, 0));
                }
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            }
          }
          Var::Global(_) => {
            if let Value::Immediate(imm) = vix {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::LB(rt2, ra, imm));
                } else {
                  r.push(Instruction::LW(rt2, ra, 4*imm));
                }
                r.push(Instruction::LA(rt1, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            } else {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let ra = vax.into_register(Some(rt1), r, &ls);
                let ri = vix.into_register(Some(rt2), r, &ls);
                if sza == 1 {
                  r.push(Instruction::AddI(rt2, ri, 0));
                  r.push(Instruction::Add(rt2, ra, rt2));
                  r.push(Instruction::LB(rt2, rt2, 0));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt2, ra, rt2));
                  r.push(Instruction::LW(rt2, rt2, 0));
                }
                r.push(Instruction::LA(rt1, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::AssignmentLoc(SymLoc(name,t,offset), value @ (Expr::Word(_) | Expr::RefField(_,_,_) | Expr::RefRefField(_,_,_))) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vvx = Value::from_expr(value, ls);

        let szt = t.size(&ls.structs);

        if let Value::Immediate(wx) = vvx {
          match nx {
            Var::LocalReg(rd,_) => {
              result.push(Instruction::AddI(rd, Register::Zero, wx));
            }
            Var::Global(_) => {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                r.push(Instruction::LA(rt1, name, 0));
                r.push(Instruction::AddI(rt2, Register::Zero, wx));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            }
            Var::LocalStack(s,_) => {
              ls.with_register(&mut result, |r,rt,ls| {
                r.push(Instruction::AddI(rt, Register::Zero, wx));
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        } else {
          match nx {
            Var::LocalReg(rd,_) => {
              vvx.into_register(Some(rd), &mut result, &ls);
            }
            Var::Global(_) => {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                vvx.into_register(Some(rt2), r, &ls);
                r.push(Instruction::LA(rt1, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            }
            Var::LocalStack(s,_) => {
              ls.with_register(&mut result, |r,rt,ls| {
                vvx.into_register(Some(rt), r, &ls);
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        }
      }
      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::Unary(UnaryOperator::Neg, value)) => {
        if let Expr::Loc(SymLoc(p,pt,po)) = *value {
          let nx = ls.variables.get(&name).cloned().unwrap();
          let px = ls.variables.get(&p).cloned().unwrap();

          let vpx = Value::Var(SymLoc(p,pt,po), px);
          let szt = t.size(&ls.structs);

          match nx {
            Var::LocalReg(rd,_) => {
              let rv = vpx.into_register(Some(rd), &mut result, &ls);
              if rv != rd {
                result.push(Instruction::Sub(rd, Register::Zero, rv));
              }
            }
            Var::Global(_) => {
              if vpx.requires_register_to_load() {
                ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                  let rv = vpx.into_register(Some(rt2), r, &ls);
                  r.push(Instruction::LA(rt1, p, offset));
                  r.push(Instruction::Sub(rv, Register::Zero, rv));
                  if szt == 1 {
                    r.push(Instruction::SB(rv, rt1, 0));
                  } else {
                    r.push(Instruction::SW(rv, rt1, 0));
                  }
                });
              } else {
                ls.with_register(&mut result, |r,rt,ls| {
                  let rv = vpx.into_register(None, r, &ls);
                  r.push(Instruction::LA(rt, p, offset));
                  r.push(Instruction::Sub(rv, Register::Zero, rv));
                  if szt == 1 {
                    r.push(Instruction::SB(rv, rt, 0));
                  } else {
                    r.push(Instruction::SW(rv, rt, 0));
                  }
                });
              }
            }
            Var::LocalStack(s,_) => {
              if vpx.requires_register_to_load() {
                ls.with_register(&mut result, |r,rt,ls| {
                  let rv = vpx.into_register(Some(rt), r, &ls);
                  r.push(Instruction::Sub(rv, Register::Zero, rv));
                  if szt == 1 {
                    r.push(Instruction::SB(rv, Register::SP, s));
                  } else {
                    r.push(Instruction::SW(rv, Register::SP, s));
                  }
                });
              } else {
                let rv = vpx.into_register(None, &mut result, &ls);
                result.push(Instruction::Sub(rv, Register::Zero, rv));
                if szt == 1 {
                  result.push(Instruction::SB(rv, Register::SP, s));
                } else {
                  result.push(Instruction::SW(rv, Register::SP, s));
                }
              }
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        }
      }
      Statement::AssignmentLoc(SymLoc(name,t,offset), Expr::Binary(lhs, op, rhs)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vpx = Value::from_expr(*lhs, ls);
        let vqx = Value::from_expr(*rhs, ls);

        let szt = t.size(&ls.structs);

        if let Value::Immediate(w) = vqx {
          let instruction_fn_x = match op {
            BinaryOperator::Add => |rd,rs1,wx: i16| Instruction::AddI(rd, rs1, wx),
            BinaryOperator::Sub => |rd,rs1,wx: i16| Instruction::AddI(rd, rs1, -wx),
            BinaryOperator::LSh => |rd,rs1,wx: i16| Instruction::SLLI(rd, rs1, u8::try_from(wx).unwrap()),
            BinaryOperator::RSh => |rd,rs1,wx: i16| Instruction::SRAI(rd, rs1, u8::try_from(wx).unwrap()),
            BinaryOperator::Or  => |rd,rs1,wx: i16| Instruction::OrI(rd, rs1, wx),
            BinaryOperator::And => |rd,rs1,wx: i16| Instruction::AndI(rd, rs1, wx),
            BinaryOperator::Cmp(ComparisonOperator::Lt) => |rd,rs1,wx:i16| Instruction::SLTI(rd, rs1, wx),
            _ => todo!()
          };

          let instruction_fn = |rd, rs| instruction_fn_x(rd,rs,w);

          match nx {
            Var::LocalReg(rd,_) => {
              let rp = vpx.into_register(Some(rd), &mut result, &ls);
              result.push(instruction_fn(rd, rp));
            }
            Var::LocalStack(s,_) => {
              ls.with_register(&mut result, |r,rt,ls| {
                let rp = vpx.into_register(Some(rt), r, &ls);
                r.push(instruction_fn(rt, rp));
                if szt == 1 {
                  r.push(Instruction::SB(rt, Register::SP, s+offset));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s+offset));
                }
              });
            }
            Var::Global(_) => {
              ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                let rp = vpx.into_register(Some(rt2), r, &ls);
                r.push(instruction_fn(rt2, rp));
                r.push(Instruction::LA(rt1, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        } else {
          let instruction_fn = match op {
            BinaryOperator::Add => |rd,rs1,rs2| Instruction::Add(rd, rs1, rs2),
            BinaryOperator::Sub => |rd,rs1,rs2| Instruction::Sub(rd, rs1, rs2),
            BinaryOperator::Mul => |rd,rs1,rs2| Instruction::Mul(rd, rs1, rs2),
            BinaryOperator::Div => |rd,rs1,rs2| Instruction::Div(rd, rs1, rs2),
            BinaryOperator::Rem => |rd,rs1,rs2| Instruction::Rem(rd, rs1, rs2),
            BinaryOperator::LSh => |rd,rs1,rs2| Instruction::SLL(rd, rs1, rs2),
            BinaryOperator::RSh => |rd,rs1,rs2| Instruction::SRA(rd, rs1, rs2),
            BinaryOperator::Or  => |rd,rs1,rs2| Instruction::Or(rd, rs1, rs2),
            BinaryOperator::And => |rd,rs1,rs2| Instruction::And(rd, rs1, rs2),
            BinaryOperator::Cmp(ComparisonOperator::Lt) => |rd,rs1,rs2| Instruction::SLT(rd, rs1, rs2),
            BinaryOperator::Cmp(ComparisonOperator::Gt) => |rd,rs1,rs2| Instruction::SLT(rd, rs2, rs1),
            _ => todo!()
          };

          match nx {
            Var::LocalReg(rd,_) => {
              if vpx.requires_register_to_load() && vqx.requires_register_to_load() {
                ls.with_register(&mut result, |r,rt,ls| {
                  let rp = vpx.into_register(Some(rd), r, &ls);
                  let rq = vqx.into_register(Some(rt), r, &ls);
                  r.push(instruction_fn(rd, rp, rq));
                });
              } else {
                let rp = vpx.into_register(Some(rd), &mut result, &ls);
                let rq = vqx.into_register(Some(rd), &mut result, &ls);
                result.push(instruction_fn(rd, rp, rq));
              }
            }
            Var::LocalStack(s,_) => {
              if vpx.requires_register_to_load() && vqx.requires_register_to_load() {
                ls.with2_register(&mut result, |r,rt1,rt2,ls| {
                  let rp = vpx.into_register(Some(rt1), r, &ls);
                  let rq = vqx.into_register(Some(rt2), r, &ls);
                  r.push(instruction_fn(rt2, rp, rq));
                  if szt == 1 {
                    r.push(Instruction::SB(rt2, Register::SP, s+offset));
                  } else {
                    r.push(Instruction::SW(rt2, Register::SP, s+offset));
                  }
                });
              } else {
                ls.with_register(&mut result, |r,rt,ls| {
                  let rp = vpx.into_register(Some(rt), r, &ls);
                  let rq = vqx.into_register(Some(rt), r, &ls);
                  r.push(instruction_fn(rt, rp, rq));
                  if szt == 1 {
                    r.push(Instruction::SB(rt, Register::SP, s+offset));
                  } else {
                    r.push(Instruction::SW(rt, Register::SP, s+offset));
                  }
                });
              }
            }
            Var::Global(_) => {
              ls.with2_register(&mut result, move |r,rt1,rt2,ls| {
                let rp = vpx.into_register(Some(rt1), r, &ls);
                let rq = vqx.into_register(Some(rt2), r, &ls);
                r.push(instruction_fn(rt2, rp, rq));
                r.push(Instruction::LA(rt1, name, 0));
                if szt == 1 {
                  r.push(Instruction::SB(rt2, rt1, offset));
                } else {
                  r.push(Instruction::SW(rt2, rt1, offset));
                }
              });
            } 
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        }
      }

      Statement::AssignmentLoc(SymLoc(name,nt,offset), Expr::Ret(r)) => {
        let reg = match r {
          0 => Register::A0,
          1 => Register::A1,
          2 => Register::A2,
          3 => Register::A3,
          4 => Register::A4,
          5 => Register::A5,
          6 => Register::A6,
          7 => Register::A7,
          _ => unreachable!()
        };

        let szt = nt.size(&ls.structs);

        match ls.variables.get(&name).cloned().expect("variable undefined") {
          Var::LocalReg(rd,_) => {
            result.push(Instruction::Add(rd, reg, Register::Zero));
          }
          Var::Global(_) => {
            ls.with_register(&mut result, |r,rt,ls| {
              r.push(Instruction::LA(rt, name, 0));
              if szt == 1 {
                r.push(Instruction::SB(reg, rt, offset));
              } else {
                r.push(Instruction::SW(reg, rt, offset));
              }
            });
          }
          Var::LocalStack(s,_) => {
            if szt == 1 {
              result.push(Instruction::SB(reg, Register::SP, s+offset));
            } else {
              result.push(Instruction::SW(reg, Register::SP, s+offset));
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::Return(values) => {
        use Register::*;
        let mut ps = values.into_iter();
        let mut areg = vec![A7,A6,A5,A4,A3,A2,A1,A0];
        while let Some(Expr::Loc(SymLoc(p,t,po))) = ps.next() {
          let szt = t.size(&ls.structs);
          let ax = areg.pop().expect("too many return values");
          if let Some(v) = ls.variables.get(&p).cloned() {
            match v {
              Var::LocalReg(reg,_) => {
                result.push(Instruction::Add(ax, reg, Register::Zero));
              }
              Var::Global(_) => {
                result.push(Instruction::LA(ax, p, po));
                if t.ptr_depth() == 0 {
                  if szt == 1 { 
                    result.push(Instruction::LB(ax, ax, 0));
                  } else {
                    result.push(Instruction::LW(ax, ax, 0));
                  }
                }
              }
              Var::LocalStack(s,_) => {
                if szt == 1 {
                  result.push(Instruction::SB(ax, Register::SP, s+po));
                } else {
                  result.push(Instruction::SW(ax, Register::SP, s+po));
                }
              }
              Var::Const(_,_) | Var::Function(_) => {
                panic!("cannot assign to constant");
              }
            }
          } else {
            panic!("variable not defined");
          }
        }
        result.push(Instruction::JAL(Zero, ls.end_label));
      }

      Statement::CallLoc(sf @ SymLoc(name,GlobalType::Closure(cname,_),offset), args) => {
        use Register::*;
        let func = ls.variables.get(&name).cloned().unwrap();
        let mut areg;
        if ls.opts.nargs && ls.nargs_required.contains(&cname) {
          areg = vec![A6, A5, A4, A3, A2, A1];
          result.push(Instruction::AddI(A7, Zero, args.len() as i16));
        } else {
          areg = vec![A7, A6, A5, A4, A3, A2, A1]
        }

        let mut itargs = args.into_iter();
        let vf = Value::Var(sf, func);
        let rf = vf.into_register(Some(A0), &mut result, &ls);
        result.push(Instruction::LW(A0, rf, 4));
        while let Some(value) = itargs.next() {
          let sym = Symbol(ls.symbol_n);
          ls.symbol_n += 1;
          let ax = areg.pop().unwrap();
          ls.variables.insert(sym, Var::LocalReg(ax,GlobalType::Word(0)));
          let aloc = SymLoc(sym, GlobalType::Word(0), 0);
          let a = lower_body(ls, vec![Statement::AssignmentLoc(aloc, value)]);
          result.append(a);
        }
        match func {
          Var::LocalReg(reg,_) => {
            result.push(Instruction::LW(T0, reg, 0));
            result.push(Instruction::JALR(Register::RA, T0, 0));
          }
          Var::LocalStack(s,t) => {
            let szt = t.size(&ls.structs);
            if szt == 1 {
              result.push(Instruction::LB(Register::T0, Register::SP, s));
            } else {
              result.push(Instruction::LW(Register::T0, Register::SP, s));
            }
            result.push(Instruction::LW(T0, T0, 0));
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          Var::Global(_) => {
            result.push(Instruction::LA(Register::T0, name, 0));
            result.push(Instruction::LW(Register::T0, Register::T0, 0));
            result.push(Instruction::LW(Register::T0, Register::T0, 0));
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          fx @ Var::Const(_, ft) => {
            let rf = Value::Var(SymLoc(name, ft, 0), fx).into_register(Some(Register::T0), &mut result, &ls);
            result.push(Instruction::LW(Register::T0, Register::T0, 0));
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          Var::Function(_) => {panic!("cannot be a function and a closure at the same time")}
        }
      }

      Statement::CallLoc(SymLoc(name,t,offset), args) => {
        use Register::*;
        let func = ls.variables.get(&name).cloned().unwrap();
        let mut areg;
        if let GlobalType::Function(fname, _) = t {
          if ls.opts.nargs && ls.nargs_required.contains(&fname) {
            areg = vec![A6, A5, A4, A3, A2, A1, A0];
            result.push(Instruction::AddI(A7, Zero, args.len() as i16));
          } else {
            areg = vec![A7, A6, A5, A4, A3, A2, A1, A0]
          }
        } else {
          areg = vec![A6, A5, A4, A3, A2, A1, A0];
          result.push(Instruction::AddI(A7, Zero, args.len() as i16));
        }

        let mut itargs = args.into_iter();
        while let Some(value) = itargs.next() {
          let sym = Symbol(ls.symbol_n);
          ls.symbol_n += 1;
          let ax = areg.pop().unwrap();
          ls.variables.insert(sym, Var::LocalReg(ax,GlobalType::Word(0)));
          let aloc = SymLoc(sym, GlobalType::Word(0), 0);
          let mut a = lower_body(ls, vec![Statement::AssignmentLoc(aloc, value)]);
          result.append(a);
        }
        match func {
          Var::Function(label) => {
            result.push(Instruction::JAL(Register::RA, label));
          }
          Var::LocalReg(reg,_) => {
            result.push(Instruction::JALR(Register::RA, reg, 0));
          }
          Var::LocalStack(s,t) => {
            if t.is_byte_type() {
              result.push(Instruction::LB(Register::T0, Register::SP, s));
            } else {
              result.push(Instruction::LW(Register::T0, Register::SP, s));
            }
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          Var::Global(_) => {
            result.push(Instruction::LA(Register::T0, name, 0));
            result.push(Instruction::LW(Register::T0, Register::T0, 0));
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          fx @ Var::Const(_, ft) => {
            let rf = Value::Var(SymLoc(name, ft, 0), fx).into_register(Some(Register::T0), &mut result, &ls);
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
        }
      }

      Statement::System(name, args) => {
        use Register::*;
        let mut areg = vec![A6, A5, A4, A3, A2, A1, A0];
        let argcount = args.len();
        let mut itargs = args.into_iter();
        let mut first_arg_type = None;
        while let Some(value) = itargs.next() {
          if first_arg_type.is_none() {
            first_arg_type = Some(match &value {
              Expr::Loc(SymLoc(_,t,_)) => *t,
              Expr::LocIndex(SymLoc(_,t,_),_) => t.deref(),
              _ => GlobalType::Unknown
            });
          }
          let sym = Symbol(ls.symbol_n);
          ls.symbol_n += 1;
          let ax = areg.pop().unwrap();
          ls.variables.insert(sym, Var::LocalReg(ax,GlobalType::Word(0)));
          let aloc = SymLoc(sym, GlobalType::Word(0), 0);
          let mut a = lower_body(ls, vec![Statement::AssignmentLoc(aloc, value)]);
          result.append(a);
        }
        match name {
          SystemFunction::Break => {
            result.push(Instruction::BRK);
          }
          SystemFunction::Print => {
            match first_arg_type.expect("@print requires one argument") {
              GlobalType::String(0) => {
                result.push(Instruction::AddI(A7, Zero, 4));
                result.push(Instruction::ECall);
              }
              _ => {
                result.push(Instruction::AddI(A7, Zero, 1));
                result.push(Instruction::ECall);
              }
            }
          }
          SystemFunction::Exit => {
            result.push(Instruction::AddI(A7, Zero, 10));
            result.push(Instruction::ECall);
          }

          SystemFunction::WindowNew => {
            if argcount >= 2 {
              if argcount < 3 {
                result.push(Instruction::AddI(A2, Zero, 1000));
              }
              result.push(Instruction::AddI(A7, Zero, 128));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::WindowClose => {
            result.push(Instruction::AddI(A7, Zero, 129));
            result.push(Instruction::ECall);
          }

          SystemFunction::ImageLoad => {
            if argcount == 4 {
              result.push(Instruction::AddI(A7, Zero, 130));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::ImageInclude => {}

          SystemFunction::ImageClear => {
            if argcount == 4 {
              result.push(Instruction::AddI(A7, Zero, 131));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::ImageShow => {
            if argcount == 4 {
              result.push(Instruction::AddI(A7, Zero, 132));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundInclude => {}

          SystemFunction::SoundPlay => {
            if argcount > 0 {
              if argcount < 2 {
                result.push(Instruction::AddI(A1, Zero, 0));
              }
              if argcount < 3 {
                result.push(Instruction::AddI(A2, Zero, 0));
              }
              if argcount < 4 {
                result.push(Instruction::AddI(A3, Zero, -1));
              }
              result.push(Instruction::AddI(A7, Zero, 400));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundStop => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 401));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundPause => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 402));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundResume => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 403));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundWait => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 404));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SoundResumeQueue => {
            if argcount == 2 {
              result.push(Instruction::AddI(A7, Zero, 405));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::Sleep => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 32));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::SleepFrame => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 133));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::FastCopy => {
            if argcount == 3 {
              result.push(Instruction::AddI(A7, Zero, 300));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::PrintLn => {
            match first_arg_type.expect("@println requires one argument") {
              GlobalType::String(0) => {
                result.push(Instruction::AddI(A7, Zero, 4));
                result.push(Instruction::ECall);
              }
              _ => {
                result.push(Instruction::AddI(A7, Zero, 1));
                result.push(Instruction::ECall);
              }
            }
            result.push(Instruction::AddI(A0, Zero, '\n' as i16));
            result.push(Instruction::AddI(A7, Zero, 11));
            result.push(Instruction::ECall);
          }

          SystemFunction::Malloc => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 9));
              result.push(Instruction::ECall);
            }
          }

          SystemFunction::Free => {
            if argcount == 1 {
              result.push(Instruction::AddI(A7, Zero, 301));
              result.push(Instruction::ECall);
            }
          }
        }
      }

      Statement::Label(p) => {
        result.push(Instruction::Label(p));
      }
      Statement::Goto(p) => {
        result.push(Instruction::JAL(Register::Zero, p));
      }
      Statement::Meta(Meta::StartScope) => {
        ls.stack.push();
        ls.variables = ls.variables.clone().push();
      }
      Statement::Meta(Meta::EndScope) => {
        for (n,v) in ls.variables.current() {
          if let Var::LocalReg(r,_) = v {
            ls.push_register(n,r);
          }
        }
        ls.stack.pop();
        ls.variables = ls.variables.clone().pop().unwrap();
      }
      Statement::Meta(_) => {}
      ex => {
        panic!("lowering failed: {:?}", ex);
      }
    }
  }
  return result;
}

struct Branch {
  prefix: Instructions,
  branch: Instructions,
  bstart: Instructions,
  suffix: Instructions,
}

struct ExprRegister {
  register: Register,
  prefix: Instructions,
  bstart: Instructions,
  suffix: Instructions,
}

fn lower_boolean_expr(ls: &mut LowerState, ast: BooleanExpr, label: Symbol) -> Branch {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {}
    BooleanExpr::Literal(false) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label));
    }

    BooleanExpr::Loc(SymLoc(symbol,_,_)) => {
      match ls.variables.get(&symbol).cloned() {
        Some(Var::LocalReg(register,_)) => {
          branch.push(Instruction::BEq(register, Register::Zero, label));
        }
        Some(_) => {
          panic!("lowering failed");
        }
        None => {
          panic!("variable not defined");
        }
      }
    }

    BooleanExpr::ComparisonSym(SymLoc(lhs,lt,lo), op, SymLoc(rhs,rt,ro)) => {
      let v0 = ls.variables.get(&lhs).expect("variable not defined");
      let v1 = ls.variables.get(&rhs).expect("variable not defined");

      let vv0 = Value::Var(SymLoc(lhs,lt,lo), *v0);
      let vv1 = Value::Var(SymLoc(rhs,rt,ro), *v1);

      let mut r0 = Register::Zero;
      let mut r1 = Register::Zero;
      if vv0.requires_register_to_load() && vv1.requires_register_to_load() {
        if let Some(rt1) = ls.pop_register(false) {
          if let Some(rt2) = ls.pop_register(false) {
            r0 = vv0.into_register(Some(rt1), &mut prefix, &ls);
            r1 = vv1.into_register(Some(rt2), &mut prefix, &ls);
            ls.push_register(Symbol(0), rt2); 
            ls.push_register(Symbol(0), rt1); 
          } else {
            todo!();
          }
        } else {
          todo!();
        }
      } else if vv0.requires_register_to_load() || vv1.requires_register_to_load() {
        if let Some(rt) = ls.pop_register(false) {
          r0 = vv0.into_register(Some(rt), &mut prefix, &ls);
          r1 = vv1.into_register(Some(rt), &mut prefix, &ls);
          ls.push_register(Symbol(0), rt); 
        } else {
          todo!();
        }
      } else {
        r0 = vv0.into_register(None, &mut prefix, &ls);
        r1 = vv1.into_register(None, &mut prefix, &ls);
      }

      match op {
        ComparisonOperator::Eq => {
          branch.push(Instruction::BNe(r0,r1,label));
        }
        ComparisonOperator::NEq => {
          branch.push(Instruction::BEq(r0,r1,label));
        }
        ComparisonOperator::Lt => {
          branch.push(Instruction::BGe(r0,r1,label));
        }
        ComparisonOperator::LEq => {
          branch.push(Instruction::BLt(r1,r0,label));
        }
        ComparisonOperator::Gt => {
          branch.push(Instruction::BGe(r1,r0,label));
        }
        ComparisonOperator::GEq => {
          branch.push(Instruction::BLt(r0,r1,label));
        }
      }
    }

    BooleanExpr::Not(negated) => {
      return lower_negated_boolean_expr(ls, *negated, label);
    }

    a => {
      panic!("lowering failed: {:?}", a);
    }
  }
  return Branch { prefix, branch, bstart, suffix };
}

fn lower_negated_boolean_expr(ls: &mut LowerState, ast: BooleanExpr, label: Symbol) -> Branch {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label));
    }
    BooleanExpr::Literal(false) => {}

    BooleanExpr::Loc(SymLoc(symbol,_,_)) => {
      match ls.variables.get(&symbol).cloned() {
        Some(Var::LocalReg(register,_)) => {
          branch.push(Instruction::BNe(register, Register::Zero, label));
        }
        Some(_) => {
          panic!("lowering failed");
        }
        _ => {
          panic!("variable not defined");
        }
      }
    }

    BooleanExpr::ComparisonSym(SymLoc(lhs,lt,lo), op, SymLoc(rhs,rt,ro)) => {
      let v0 = ls.variables.get(&lhs).expect("variable not defined");
      let v1 = ls.variables.get(&rhs).expect("variable not defined");

      let vv0 = Value::Var(SymLoc(lhs,lt,lo), *v0);
      let vv1 = Value::Var(SymLoc(rhs,rt,ro), *v1);

      let mut r0 = Register::Zero;
      let mut r1 = Register::Zero;
      if vv0.requires_register_to_load() && vv1.requires_register_to_load() {
        if let Some(rt1) = ls.pop_register(false) {
          if let Some(rt2) = ls.pop_register(false) {
            r0 = vv0.into_register(Some(rt1), &mut prefix, &ls);
            r1 = vv1.into_register(Some(rt2), &mut prefix, &ls);
            ls.push_register(Symbol(0), rt2); 
            ls.push_register(Symbol(0), rt1); 
          } else {
            todo!();
          }
        } else {
          todo!();
        }
      } else if vv0.requires_register_to_load() || vv1.requires_register_to_load() {
        if let Some(rt) = ls.pop_register(false) {
          r0 = vv0.into_register(Some(rt), &mut prefix, &ls);
          r1 = vv1.into_register(Some(rt), &mut prefix, &ls);
          ls.push_register(Symbol(0), rt); 
        } else {
          todo!();
        }
      } else {
        r0 = vv0.into_register(None, &mut prefix, &ls);
        r1 = vv1.into_register(None, &mut prefix, &ls);
      }

      match op {
        ComparisonOperator::Eq => {
          branch.push(Instruction::BEq(r0,r1,label));
        }
        ComparisonOperator::NEq => {
          branch.push(Instruction::BNe(r0,r1,label));
        }
        ComparisonOperator::Lt => {
          branch.push(Instruction::BLt(r0,r1,label));
        }
        ComparisonOperator::LEq => {
          branch.push(Instruction::BGe(r1,r0,label));
        }
        ComparisonOperator::Gt => {
          branch.push(Instruction::BLt(r1,r0,label));
        }
        ComparisonOperator::GEq => {
          branch.push(Instruction::BGe(r0,r1,label));
        }
      }
    }

    BooleanExpr::Not(negated) => {
      return lower_boolean_expr(ls, *negated, label);
    }
    _ => {
      panic!("lowering failed");
    }
  }
  return Branch { prefix, branch, bstart, suffix };
}

