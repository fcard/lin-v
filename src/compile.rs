use crate::parser::*;
use crate::ast::*;
use crate::simplify::*;
use crate::machine_ast::*;
use crate::saved::*;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
enum Var {
  LocalReg(Register),
  LocalPtrExpr(Expr),
  LocalPtrOffset(Symbol,i16),
  Global,
}

#[derive(Clone, Debug, PartialEq)]
struct LowerState {
  variables: HashMap<Symbol, Var>,
  temp_registers: Vec<Register>,
  saved_registers: Vec<Register>,
  end_label: Symbol,
  symbol_n: usize,
  max_reg: usize,
  reg_n: usize,
  saved: HashMap<Symbol, bool>,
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
  fn new(variables: HashMap<Symbol, Var>, temp_registers: Vec<Register>,
         saved_registers: Vec<Register>, end_label: Symbol,
         symbol_n: usize, max_reg: usize, reg_n: usize,
         saved: HashMap<Symbol,bool>) -> Self {
    return LowerState {
      variables,
      temp_registers,
      saved_registers,
      end_label,
      symbol_n,
      max_reg,
      reg_n,
      saved
    };
  }

  fn update(&mut self, ls: LowerState) {
    self.symbol_n = ls.symbol_n;
    self.max_reg = ls.max_reg;
  }

  fn peek_register(&mut self) -> Option<Register> {
    if let Some(register) = self.temp_registers.last() {
      return Some(register.clone());
    } else {
      return None;
    }
  }

  fn peek2_register(&mut self) -> Option<(Register,Register)> {
    if let (Some(r0), Some(r1)) = (self.temp_registers.last(), self.temp_registers.get(self.temp_registers.len()-2)) {
      return Some((r0.clone(), r1.clone()));
    } else {
      return None;
    }
  }

  fn push_register(&mut self, sym: Symbol, reg: Register) {
    use Register::*;
    match reg {
      T0|T1|T2|T3|T4|T5|T6 => self.temp_registers.push(reg),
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
}

pub fn compile(src: &str, path: &str) -> String {
  let mut result = Vec::new();
  let (data, text, main) = lower(src, path);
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
  for tx in text {
    let cr = compile_reg;
    match tx {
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
      Instruction::LA(rd, Symbol(n)) => {
        result.push(format!("  la {}, linv.label{}", cr(rd), n));
      }
      Instruction::LUI(rd, w) => {
        result.push(format!("  lui {}, {}", cr(rd), w));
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

pub fn lower(src: &str, path: &str) -> (Vec<Directive>, Vec<Instruction>, Symbol) {
  use Register::*;
  let (ast, symbol_map) = parse(src, PathBuf::from(path)).unwrap(); 
  let main = symbol_map.get("main").expect("cannot find main function");
  let (mut ast, mut symbol_n) = simplify(ast, symbol_map.len());
  let mut instructions = Instructions::new();

  find_saved(&mut ast);

  let data = ast.data;
  let text = ast.text;  

  let mut data_res = Vec::new();

  let mut variables = HashMap::new();
  let temp_registers = vec![T6, T5, T4, T3, T2, T1, T0];
  let saved_registers = vec![S11, S10, S9, S8, S7, S6, S5, S4, S3, S2, S1, S0]; 

  for global_def in data {
    let name = global_def.name;

    variables.insert(name, Var::Global);

    match global_def.value {
      GlobalValue::Word(words) => {
        let mut ws = Vec::new();
        for w in words {
          match w {
            Word::Signed(i) => ws.push(i),
            Word::Unsigned(i) => ws.push(i32::try_from(i).unwrap()),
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

  for function in text {
    let mut vars = variables.clone();
    let treg = temp_registers.clone();
    let mut sreg = saved_registers.clone();
    let name = function.name;
    let args = function.args;
    let body = function.body;
    let mut areg = vec![A7,A6,A5,A4,A3,A2,A1,A0];
    let saved = function.saved.clone();
    let end = Symbol(symbol_n);

    let mut saved_args = Instructions::new();
    for arg in args {
      let ax = areg.pop().unwrap();
      if saved.get(&arg).cloned().unwrap_or(false) {
        let sx = sreg.pop().unwrap();
        vars.insert(arg, Var::LocalReg(sx));
        saved_args.push(Instruction::Add(sx, ax, Zero));
      } else {
        vars.insert(arg, Var::LocalReg(ax));
      }
    }

    let (lbody, ls) = lower_body(LowerState::new(vars, treg, sreg, end, symbol_n+1, 0, 0, saved), body);
    symbol_n = ls.symbol_n;
    instructions.push(Instruction::Label(name));
    let n = function.saved.len() + ls.max_reg;
    instructions.push(Instruction::AddI(SP, SP, -i16::try_from(4 * (n+1)).unwrap()));
    instructions.push(Instruction::SW(RA, SP, 0));
    for i in 0..n {
      let sx = saved_registers[11-i];
      instructions.push(Instruction::SW(sx, SP, i16::try_from(4 * (i+1)).unwrap()));
    }
    instructions.append(saved_args);
    instructions.append(lbody);
    instructions.push(Instruction::Label(end));
    instructions.push(Instruction::LW(RA, SP, 0));
    for i in 0..n {
      let sx = saved_registers[11-i];
      instructions.push(Instruction::LW(sx, SP, i16::try_from(4 * (i+1)).unwrap()));
    }
    instructions.push(Instruction::AddI(SP, SP, i16::try_from(4 * (n+1)).unwrap()));
    instructions.push(Instruction::JALR(Zero, RA, 0));
  }

  return (data_res, instructions.into_iter().collect(), Symbol(*main));
}

fn lower_body(mut ls: LowerState, ast: Vec<Statement>) -> (Instructions, LowerState) {
  let mut result = Instructions::new();
  for stmt in ast {
    match stmt {
      Statement::If(condition, body, elsc) => {
        let elabel = Symbol(ls.symbol_n);
        ls.symbol_n += 1;

        let (b,n0) = lower_boolean_expr(ls.clone(), condition, elabel);
        let (p,n1) = lower_body(n0, body);
        let (q,n2) = lower_body(n1, elsc);
        ls.update(n2);
      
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

      Statement::LetTemp(name) => {
        if let Some(reg) = ls.pop_register(ls.saved.contains_key(&name)) {
          ls.variables.insert(name, Var::LocalReg(reg));
        } else {
          panic!("all registers used up!");
        }
      }

      Statement::Unlet(name) => {
        match ls.variables.remove(&name) {
          Some(Var::LocalReg(reg)) => {
            ls.push_register(name, reg);
          }
          Some(_) => {
            panic!("cannot unlet non-register variable at this moment");
          }
          None => {}
        }
      }

      Statement::ArrayAssignmentSym(name, index, value) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ix = ls.variables.get(&index).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();

        match (nx, ix, vx) {
          (Var::LocalReg(rd), Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::SLLI(rt, rs1, 2));
              result.push(Instruction::Add(rt, rd, rt));
              result.push(Instruction::SW(rs2, rt, 0));
            } else {
              result.push(Instruction::Add(rd, rd, rs1));
              result.push(Instruction::Add(rd, rd, rs1));
              result.push(Instruction::Add(rd, rd, rs1));
              result.push(Instruction::Add(rd, rd, rs1));
              result.push(Instruction::SW(rs2, rd, 0));
              result.push(Instruction::Sub(rd, rd, rs1));
              result.push(Instruction::Sub(rd, rd, rs1));
              result.push(Instruction::Sub(rd, rd, rs1));
              result.push(Instruction::Sub(rd, rd, rs1));
            }
          }
          (Var::Global, Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            if let Some((rt1,rt2)) = ls.peek2_register() {
              result.push(Instruction::LA(rt1, name));
              result.push(Instruction::SLLI(rt2, rs1, 2));
              result.push(Instruction::Add(rt2, rt2, rt1));
              result.push(Instruction::SW(rs2, rt2, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SLLI(Register::T1, rs1, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, Register::T0));
              result.push(Instruction::SW(rs2, Register::T1, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }

          (Var::LocalReg(rd), Var::LocalReg(rs1), Var::Global) => {
            if let Some((rt1,rt2)) = ls.peek2_register() {
              result.push(Instruction::SLLI(rt2, rs1, 2));
              result.push(Instruction::Add(rt2, rt2, rd));
              result.push(Instruction::LA(rt1, value));
              result.push(Instruction::LW(rt1, rt1, 0));
              result.push(Instruction::SW(rt1, rt2, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));

              result.push(Instruction::SLLI(Register::T1, rs1, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, rd));
              result.push(Instruction::LA(Register::T0, value));
              result.push(Instruction::LW(Register::T0, Register::T0, 0));
              result.push(Instruction::SW(Register::T0, Register::T1, 0));

              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }

          (Var::Global, Var::LocalReg(rs1), Var::Global) => {
            if let Some((rt1,rt2)) = ls.peek2_register() {
              result.push(Instruction::LA(rt1, name));
              result.push(Instruction::SLLI(rt2, rs1, 2));
              result.push(Instruction::Add(rt2, rt2, rt1));
              result.push(Instruction::LA(rt1, value));
              result.push(Instruction::LW(rt1, rt1, 0));
              result.push(Instruction::SW(rt1, rt2, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));

              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SLLI(Register::T1, rs1, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, Register::T0));
              result.push(Instruction::LA(Register::T0, value));
              result.push(Instruction::LW(Register::T0, Register::T0, 0));
              result.push(Instruction::SW(Register::T0, Register::T1, 0));

              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::ArrayAssignmentWord(name, index, value) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();
        let ix = match index {
          Word::Signed(n) => i16::try_from(n).unwrap(),
          Word::Unsigned(n) => i16::try_from(n).unwrap(),
        };

        match (nx, vx) {
          (Var::LocalReg(rd), Var::LocalReg(rs1)) => {
            result.push(Instruction::SW(rs1, rd, 4*ix));
          }
          (Var::Global, Var::LocalReg(rs)) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, name));
              result.push(Instruction::SW(rs, rt, 4*ix));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(rs, Register::T0, 4*ix));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }

          (Var::LocalReg(rd), Var::Global) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, value));
              result.push(Instruction::LW(rt, rt, 0));
              result.push(Instruction::SW(rt, rd, 4*ix));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));

              result.push(Instruction::LA(Register::T0, value));
              result.push(Instruction::LW(Register::T0, Register::T0, 0));
              result.push(Instruction::SW(Register::T0, rd, 4*ix));

              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }

          (Var::Global, Var::Global) => {
            if let Some((rt1,rt2)) = ls.peek2_register() {
              result.push(Instruction::LA(rt1, name));
              result.push(Instruction::LA(rt2, value));
              result.push(Instruction::LW(rt2, rt2, 0));
              result.push(Instruction::SW(rt2, rt1, 4*ix));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));

              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::LA(Register::T1, value));
              result.push(Instruction::LW(Register::T1, Register::T1, 0));
              result.push(Instruction::SW(Register::T1, Register::T0, 4*ix));

              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ident(p)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let px = ls.variables.get(&p).cloned().unwrap();
        match (nx, px) {
          (Var::LocalReg(rd), Var::LocalReg(rs)) => {
            result.push(Instruction::Add(rd, rs, Register::Zero));
          }
          (Var::LocalReg(rd), Var::Global) => {
            result.push(Instruction::LA(rd, p));
            result.push(Instruction::LW(rd, rd, 0));
          }
          (Var::LocalReg(rd), Var::LocalPtrOffset(ptr,offset)) => {
            result.push(Instruction::LA(rd, ptr));
            result.push(Instruction::LW(rd, rd, offset));
          }
          (Var::LocalReg(_rd), Var::LocalPtrExpr(_expr)) => {
            panic!("cannot compile with generic pointer expression at this moment");
          }
          (Var::Global, Var::LocalReg(rs)) => {
            if let Some(reg) = ls.peek_register() {
              result.push(Instruction::LA(reg, p));
              result.push(Instruction::SW(rs, reg, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, p));
              result.push(Instruction::SW(rs, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::LocalPtrOffset(ptr,offset), Var::LocalReg(rs)) => {
            if let Some(reg) = ls.peek_register() {
              result.push(Instruction::LA(reg, ptr));
              result.push(Instruction::SW(rs, reg, offset));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, ptr));
              result.push(Instruction::SW(rs, Register::T0, offset));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::LocalPtrExpr(_), Var::LocalReg(_)) => {
            panic!("cannot compile with generic pointer expression at this moment");
          }
          (Var::Global, Var::Global) => {
            if let Some((rs1,rs2)) = ls.peek2_register() {
            }
          }
          _ => {
            todo!();
          }
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::RefIndexSym(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        let ix = ls.variables.get(&index).cloned().unwrap();
        match (nx, ax, ix) {
          (Var::LocalReg(rd), Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            result.push(Instruction::SLLI(rd, rs2, 2));
            result.push(Instruction::Add(rd, rs1, rd));
          }
          (Var::LocalReg(rd), Var::Global, Var::LocalReg(rs)) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, array));
              result.push(Instruction::SLLI(rd, rs, 2));
              result.push(Instruction::Add(rd, rt, rd));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::SLLI(rd, rs, 2));
              result.push(Instruction::Add(rd, Register::T0, rd));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::Global, Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::SLLI(rd2, rs2, 2));
              result.push(Instruction::Add(rd2, rs1, rd2));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::SLLI(Register::T1, rs2, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, rs1));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          (Var::Global, Var::Global, Var::LocalReg(rs2)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::LA(rd1, array));
              result.push(Instruction::SLLI(rd2, rs2, 2));
              result.push(Instruction::Add(rd2, rd1, rd2));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::SLLI(Register::T1, rs2, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, Register::T0));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::RefIndexWord(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        let ix = match index {
          Word::Signed(i) => i16::try_from(i).unwrap(),
          Word::Unsigned(i) => i16::try_from(i).unwrap()
        };
        match (nx, ax) {
          (Var::LocalReg(rd), Var::LocalReg(rs1)) => {
            result.push(Instruction::AddI(rd, rs1, ix*4));
          }
          (Var::LocalReg(rd), Var::Global) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, array));
              result.push(Instruction::AddI(rd, rt, ix*4));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::AddI(rd, Register::T0, ix*4));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::Global, Var::LocalReg(rs1)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::AddI(rd2, rs1, ix*4));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::T1, rs1, ix*4));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          (Var::Global, Var::Global) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::LA(rd1, array));
              result.push(Instruction::AddI(rd1, rd1, ix*4));
              result.push(Instruction::LA(rd2, name));
              result.push(Instruction::SW(rd1, rd2, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::AddI(Register::T0, Register::T0, ix*4));
              result.push(Instruction::LA(Register::T1, name));
              result.push(Instruction::SW(Register::T0, Register::T1, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::IndexSym(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        let ix = ls.variables.get(&index).cloned().unwrap();
        match (nx, ax, ix) {
          (Var::LocalReg(rd), Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            result.push(Instruction::SLLI(rd, rs2, 2));
            result.push(Instruction::Add(rd, rs1, rd));
            result.push(Instruction::LW(rd, rd, 0));
          }
          (Var::LocalReg(rd), Var::Global, Var::LocalReg(rs)) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, array));
              result.push(Instruction::SLLI(rd, rs, 2));
              result.push(Instruction::Add(rd, rt, rd));
              result.push(Instruction::LW(rd, rd, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::SLLI(rd, rs, 2));
              result.push(Instruction::Add(rd, Register::T0, rd));
              result.push(Instruction::LW(rd, rd, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::Global, Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::SLLI(rd2, rs2, 2));
              result.push(Instruction::Add(rd2, rs1, rd2));
              result.push(Instruction::LW(rd2, rd2, 0));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::SLLI(Register::T1, rs2, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, rs1));
              result.push(Instruction::LW(Register::T1, Register::T1, 0));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          (Var::Global, Var::Global, Var::LocalReg(rs2)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::LA(rd1, array));
              result.push(Instruction::SLLI(rd2, rs2, 2));
              result.push(Instruction::Add(rd2, rd1, rd2));
              result.push(Instruction::LW(rd2, rd2, 0));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::SLLI(Register::T1, rs2, 2));
              result.push(Instruction::Add(Register::T1, Register::T1, Register::T0));
              result.push(Instruction::LW(Register::T1, Register::T1, 0));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::IndexWord(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        let ix = match index {
          Word::Signed(i) => i16::try_from(i).unwrap(),
          Word::Unsigned(i) => i16::try_from(i).unwrap()
        };
        match (nx, ax) {
          (Var::LocalReg(rd), Var::LocalReg(rs1)) => {
            result.push(Instruction::LW(rd, rs1, ix*4));
          }
          (Var::LocalReg(rd), Var::Global) => {
            if let Some(rt) = ls.peek_register() {
              result.push(Instruction::LA(rt, array));
              result.push(Instruction::LW(rd, rt, ix*4));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::LW(rd, Register::T0, ix*4));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          (Var::Global, Var::LocalReg(rs1)) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::LW(rd2, rs1, ix*4));
              result.push(Instruction::LA(rd1, name));
              result.push(Instruction::SW(rd2, rd1, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LW(Register::T1, rs1, ix*4));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(Register::T1, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          (Var::Global, Var::Global) => {
            if let Some((rd1,rd2)) = ls.peek2_register() {
              result.push(Instruction::LA(rd1, array));
              result.push(Instruction::LW(rd1, rd1, ix*4));
              result.push(Instruction::LA(rd2, name));
              result.push(Instruction::SW(rd1, rd2, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -8));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::SW(Register::T1, Register::SP, 4));
              result.push(Instruction::LA(Register::T0, array));
              result.push(Instruction::LW(Register::T0, Register::T0, ix*4));
              result.push(Instruction::LA(Register::T1, name));
              result.push(Instruction::SW(Register::T0, Register::T1, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::LW(Register::T1, Register::SP, 4));
              result.push(Instruction::AddI(Register::SP, Register::SP, 8));
            }
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Word(word)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let wn;
        let wx;
        match word {
          Word::Signed(n) => {wn = n as u32; wx = i16::try_from(n)}
          Word::Unsigned(n) => {wn = n; wx = i16::try_from(n)}
        }
        if let Ok(wx) = wx {
          match nx {
            Var::LocalReg(rd) => {
              result.push(Instruction::AddI(rd, Register::Zero, wx));
            }
            Var::Global => {
              if let Some((r0,r1)) = ls.peek2_register() {
                result.push(Instruction::LA(r0, name));
                result.push(Instruction::AddI(r1, Register::Zero, wx));
                result.push(Instruction::SW(r1, r0, 0));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(Register::T0, name));
                result.push(Instruction::AddI(Register::T1, Register::Zero, wx));
                result.push(Instruction::SW(Register::T1, Register::T0, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            Var::LocalPtrOffset(ptr,offset) => {
              if let Some((r0,r1)) = ls.peek2_register() {
                result.push(Instruction::LA(r0, ptr));
                result.push(Instruction::AddI(r1, Register::Zero, wx));
                result.push(Instruction::SW(r1, r0, offset));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(Register::T0, ptr));
                result.push(Instruction::AddI(Register::T1, Register::Zero, wx));
                result.push(Instruction::SW(Register::T1, Register::T0, offset));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            Var::LocalPtrExpr(_expr) => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
        } else {
          let mut wl = (wn & 0x00000fff) as i16;
          let mut wh = wn >> 12;
          if wl > 2047 {
            wh += 1;
            wl = ((wl as u16) | 0xf000) as i16;
          }
          match nx {
            Var::LocalReg(rd) => {
              result.push(Instruction::LUI(rd, wh));
              result.push(Instruction::AddI(rd, rd, wl));
            }
            Var::Global => {
              if let Some((r0,r1)) = ls.peek2_register() {
                result.push(Instruction::LA(r0, name));
                result.push(Instruction::LUI(r1, wh));
                result.push(Instruction::AddI(r1, r1, wl));
                result.push(Instruction::SW(r1, r0, 0));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(Register::T0, name));
                result.push(Instruction::LUI(Register::T1, wh));
                result.push(Instruction::AddI(Register::T1, Register::T1, wl));
                result.push(Instruction::SW(Register::T1, Register::T0, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            Var::LocalPtrOffset(ptr,offset) => {
              if let Some((r0,r1)) = ls.peek2_register() {
                result.push(Instruction::LA(r0, ptr));
                result.push(Instruction::LUI(r1, wh));
                result.push(Instruction::AddI(r1, r1, wl));
                result.push(Instruction::SW(r1, r0, offset));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(Register::T0, ptr));
                result.push(Instruction::LUI(Register::T1, wh));
                result.push(Instruction::AddI(Register::T1, Register::T1, wl));
                result.push(Instruction::SW(Register::T1, Register::T0, offset));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            Var::LocalPtrExpr(_expr) => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
        }
      }
      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Binary(lhs, op, rhs)) => {
        if let (Expr::Ident(p), Expr::Ident(q)) = (*lhs.clone(), *rhs.clone()) {
          let nx = ls.variables.get(&name).cloned().unwrap();
          let px = ls.variables.get(&p).cloned().unwrap();
          let qx = ls.variables.get(&q).cloned().unwrap();
          let instruction_fn = match op {
            BinaryOperator::Add => |rd,rs1,rs2| Instruction::Add(rd, rs1, rs2),
            BinaryOperator::Sub => |rd,rs1,rs2| Instruction::Sub(rd, rs1, rs2),
            BinaryOperator::Mul => |rd,rs1,rs2| Instruction::Mul(rd, rs1, rs2),
            BinaryOperator::Div => |rd,rs1,rs2| Instruction::Div(rd, rs1, rs2),
            BinaryOperator::LSh => |rd,rs1,rs2| Instruction::SLL(rd, rs1, rs2),
            BinaryOperator::RSh => |rd,rs1,rs2| Instruction::SRA(rd, rs1, rs2),
            BinaryOperator::Or  => |rd,rs1,rs2| Instruction::Or(rd, rs1, rs2),
            BinaryOperator::And => |rd,rs1,rs2| Instruction::And(rd, rs1, rs2),
            BinaryOperator::Cmp(ComparisonOperator::Lt) => |rd,rs1,rs2| Instruction::SLT(rd, rs1, rs2),
            BinaryOperator::Cmp(ComparisonOperator::Gt) => |rd,rs1,rs2| Instruction::SLT(rd, rs2, rs1),
            _ => todo!()
          };
          match (nx, px, qx) {
            (Var::LocalReg(rd), Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
              result.push(instruction_fn(rd, rs1, rs2));
            }
            (Var::LocalReg(rd), Var::LocalReg(rs1), Var::Global) => {
              result.push(Instruction::LA(rd, q));
              result.push(Instruction::LW(rd, rd, 0));
              result.push(instruction_fn(rd, rs1, rd));
            }
            (Var::LocalReg(rd), Var::Global, Var::LocalReg(rs2)) => {
              result.push(Instruction::LA(rd, p));
              result.push(Instruction::LW(rd, rd, 0));
              result.push(instruction_fn(rd, rd, rs2));
            }
            (Var::LocalReg(rd), Var::Global, Var::Global) => {
              if let Some(reg) = ls.peek_register() {
                result.push(Instruction::LA(rd, p));
                result.push(Instruction::LA(reg, q));
                result.push(Instruction::LW(rd, rd, 0));
                result.push(Instruction::LW(reg, reg, 0));
                result.push(instruction_fn(rd, rd, reg));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -4));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::LA(rd, p));
                result.push(Instruction::LA(Register::T0, q));
                result.push(Instruction::LW(rd, rd, 0));
                result.push(Instruction::LW(Register::T0, Register::T0, 0));
                result.push(instruction_fn(rd, rd, Register::T0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::AddI(Register::SP, Register::SP, 4));
              }
            }
            (Var::Global, Var::LocalReg(rs1), Var::LocalReg(rs2)) => {
              if let Some((rt1,rt2)) = ls.peek2_register() {
                result.push(Instruction::LA(rt1, name));
                result.push(instruction_fn(rt2, rs1, rs2));
                result.push(Instruction::SW(rt2, rt1, 0));
              } else {
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(Register::T0, name));
                result.push(instruction_fn(Register::T1, rs1, rs2));
                result.push(Instruction::SW(Register::T1, Register::T0, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            (Var::Global, Var::LocalReg(rs1), Var::Global) => {
              if let Some((rt1,rt2)) = ls.peek2_register() {
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::LA(rt2, q));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rs1, rt2));
                result.push(Instruction::SW(rt2, rt1, 0));
              } else {
                let rt1 = Register::T0;
                let rt2 = Register::T1;
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::LA(rt2, q));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rs1, rt2));
                result.push(Instruction::SW(rt2, rt1, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            (Var::Global, Var::Global, Var::LocalReg(rs2)) => {
              if let Some((rt1,rt2)) = ls.peek2_register() {
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::LA(rt2, p));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rt2, rs2));
                result.push(Instruction::SW(rt2, rt1, 0));
              } else {
                let rt1 = Register::T0;
                let rt2 = Register::T1;
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::LW(rt1, rt1, 0));
                result.push(Instruction::LA(rt2, p));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rt2, rs2));
                result.push(Instruction::SW(rt2, rt1, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            (Var::Global, Var::Global, Var::Global) => {
              if let Some((rt1,rt2)) = ls.peek2_register() {
                result.push(Instruction::LA(rt1, p));
                result.push(Instruction::LW(rt1, rt1, 0));
                result.push(Instruction::LA(rt2, q));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rt1, rt2));
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::SW(rt2, rt1, 0));
              } else {
                let rt1 = Register::T0;
                let rt2 = Register::T1;
                result.push(Instruction::AddI(Register::SP, Register::SP, -8));
                result.push(Instruction::SW(Register::T0, Register::SP, 0));
                result.push(Instruction::SW(Register::T1, Register::SP, 4));
                result.push(Instruction::LA(rt1, p));
                result.push(Instruction::LW(rt1, rt1, 0));
                result.push(Instruction::LA(rt2, q));
                result.push(Instruction::LW(rt2, rt2, 0));
                result.push(instruction_fn(rt2, rt1, rt2));
                result.push(Instruction::LA(rt1, name));
                result.push(Instruction::SW(rt2, rt1, 0));
                result.push(Instruction::LW(Register::T0, Register::SP, 0));
                result.push(Instruction::LW(Register::T1, Register::SP, 4));
                result.push(Instruction::AddI(Register::SP, Register::SP, 8));
              }
            }
            _ => {
              todo!();
            }
          }
        } else if let (Expr::Ident(p), Expr::Word(w)) = (*lhs.clone(), *rhs.clone()) {
          let nx = ls.variables.get(&name).cloned().unwrap();
          let px = ls.variables.get(&p).cloned().unwrap();
          let ww = match w {
            Word::Signed(w) => i16::try_from(w).unwrap(),
            Word::Unsigned(w) => i16::try_from(w).unwrap(),
          };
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
          let instruction_fn = |rd, rs| instruction_fn_x(rd,rs,ww);
          match (nx, px) {
            (Var::LocalReg(rd), Var::LocalReg(rs1)) => {
              result.push(instruction_fn(rd, rs1));
            }
            (Var::LocalReg(rd), Var::Global) => {
              result.push(Instruction::LA(rd, p));
              result.push(Instruction::LW(rd, rd, 0));
              result.push(instruction_fn(rd, rd));
            }
            _ => {
              todo!();
            }
          }
        } else if let (Expr::Word(v), Expr::Word(w)) = (*lhs.clone(), *rhs.clone()) {
          let nx = ls.variables.get(&name).cloned().unwrap();
          let ww = match w {
            Word::Signed(w) => i16::try_from(w).unwrap(),
            Word::Unsigned(w) => i16::try_from(w).unwrap(),
          };
          let vw = match v {
            Word::Signed(w) => i16::try_from(w).unwrap(),
            Word::Unsigned(w) => i16::try_from(w).unwrap(),
          };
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
          let instruction_fn = |rd, rs| instruction_fn_x(rd,rs,ww);
          match nx {
            Var::LocalReg(rd) => {
              result.push(Instruction::AddI(rd, Register::Zero, vw));
              result.push(instruction_fn(rd, rd));
            }
            _ => todo!()
          }
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ret(r)) => {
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
        match ls.variables.get(&name).cloned().expect("variable undefined") {
          Var::LocalReg(rd) => {
            result.push(Instruction::Add(rd, reg, Register::Zero));
          }
          Var::LocalPtrOffset(ptr,offset) => {
            if let Some(rd) = ls.peek_register() {
              result.push(Instruction::LA(rd, ptr));
              result.push(Instruction::SW(reg, rd, offset));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, ptr));
              result.push(Instruction::SW(reg, Register::T0, offset));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
              result.push(Instruction::AddI(Register::SP, Register::SP, 4));
            }
          }
          Var::Global => {
            if let Some(rd) = ls.peek_register() {
              result.push(Instruction::LA(rd, name));
              result.push(Instruction::SW(reg, rd, 0));
            } else {
              result.push(Instruction::AddI(Register::SP, Register::SP, -4));
              result.push(Instruction::SW(Register::T0, Register::SP, 0));
              result.push(Instruction::LA(Register::T0, name));
              result.push(Instruction::SW(reg, Register::T0, 0));
              result.push(Instruction::LW(Register::T0, Register::SP, 0));
            }
          }
          _ => {
            panic!("cannot compile with generic pointer expression at this moment");
          }
        }
      }

      Statement::Return(values) => {
        use Register::*;
        let mut ps = values.into_iter();
        let mut areg = vec![A7,A6,A5,A4,A3,A2,A1,A0];
        while let Some(Expr::Ident(p)) = ps.next() {
          let ax = areg.pop().expect("too many return values");
          if let Some(v) = ls.variables.get(&p).cloned() {
            match v {
              Var::LocalReg(reg) => {
                result.push(Instruction::Add(ax, reg, Register::Zero));
              }
              Var::LocalPtrOffset(ptr,offset) => {
                result.push(Instruction::LA(ax, ptr));
                result.push(Instruction::LW(ax, ax, offset));
              }
              Var::Global => {
                result.push(Instruction::LA(ax, p));
                result.push(Instruction::LW(ax, ax, 0));
              }
              _ => {
                panic!("cannot compile with generic pointer expression at this moment");
              }
            }
          } else {
            panic!("variable not defined");
          }
        }
        result.push(Instruction::JAL(Zero, ls.end_label));
      }

      Statement::Call(name, args) => {
        use Register::*;
        let mut areg = vec![A7, A6, A5, A4, A3, A2, A1, A0];
        let mut itargs = args.into_iter();
        while let Some(Expr::Ident(p)) = itargs.next() {
          let ax = areg.pop().unwrap();
          match ls.variables.get(&p).cloned().unwrap() {
            Var::LocalReg(reg) => {
              result.push(Instruction::Add(ax, reg, Register::Zero));
            }
            Var::Global => {
              result.push(Instruction::LA(ax, p));
              result.push(Instruction::LW(ax, ax, 0));
            }
            Var::LocalPtrOffset(ptr, offset) => {
              result.push(Instruction::LA(ax, ptr));
              result.push(Instruction::LW(ax, ax, offset));
            }
            _ => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
        }
        result.push(Instruction::JAL(Register::RA, name));
      }

      Statement::System(name, args) => {
        use Register::*;
        let mut areg = vec![A6, A5, A4, A3, A2, A1, A0];
        let mut itargs = args.into_iter();
        while let Some(Expr::Ident(p)) = itargs.next() {
          let ax = areg.pop().unwrap();
          match ls.variables.get(&p).cloned().unwrap() {
            Var::LocalReg(reg) => {
              result.push(Instruction::Add(ax, reg, Register::Zero));
            }
            Var::Global => {
              result.push(Instruction::LA(ax, p));
              result.push(Instruction::LW(ax, ax, 0));
            }
            Var::LocalPtrOffset(ptr, offset) => {
              result.push(Instruction::LA(ax, ptr));
              result.push(Instruction::LW(ax, ax, offset));
            }
            _ => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
        }
        match name {
          SystemFunction::Print => {
            result.push(Instruction::AddI(A7, Zero, 1));
            result.push(Instruction::ECall);
          }
          SystemFunction::Exit => {
            result.push(Instruction::AddI(A7, Zero, 10));
            result.push(Instruction::ECall);
          }
          SystemFunction::PrintLn => {
            result.push(Instruction::AddI(A7, Zero, 1));
            result.push(Instruction::ECall);
            result.push(Instruction::AddI(A0, Zero, '\n' as i16));
            result.push(Instruction::AddI(A7, Zero, 11));
            result.push(Instruction::ECall);
          }
        }
      }

      Statement::Label(p) => {
        result.push(Instruction::Label(p));
      }
      Statement::Goto(p) => {
        result.push(Instruction::JAL(Register::Zero, p));
      }
      ex => {
        panic!("lowering failed: {:?}", ex);
      }
    }
  }
  return (result, ls);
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

fn lower_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Branch, LowerState) {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {}
    BooleanExpr::Literal(false) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label));
    }

    BooleanExpr::Ident(symbol) => {
      match ls.variables.get(&symbol).cloned() {
        Some(Var::LocalReg(register)) => {
          branch.push(Instruction::BEq(register, Register::Zero, label));
        }
        Some(Var::LocalPtrOffset(ptr,offset)) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, ptr));
            prefix.push(Instruction::LW(register, register, offset));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4));
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0));
            prefix.push(Instruction::LA(Register::T0, ptr));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4));
          }
        }
        Some(Var::LocalPtrExpr(expr)) => {
          todo!();
        }
        Some(Var::Global) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, symbol));
            prefix.push(Instruction::LW(register, register, 0));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4));
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0));
            prefix.push(Instruction::LA(Register::T0, symbol));
            prefix.push(Instruction::LW(Register::T0, Register::T0, 0));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4));
          }
        }
        _ => {
          panic!("variable not defined");
        }
      }
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (l_lhs, n0) = lower_expr(ls.clone(), *lhs);
      let (l_rhs, n1) = lower_expr(n0, *rhs);
      ls.update(n1);

      let r0 = l_lhs.register;
      let r1 = l_rhs.register;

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
      prefix.append(l_lhs.prefix);
      prefix.append(l_rhs.prefix);
      bstart.append(l_lhs.bstart);
      bstart.append(l_rhs.bstart);
      suffix.append(l_lhs.suffix);
      suffix.append(l_rhs.suffix);
    }

    BooleanExpr::Not(negated) => {
      return lower_negated_boolean_expr(ls.clone(), *negated, label);
    }
    a => {
      panic!("lowering failed: {:?}", a);
    }
  }
  return (Branch { prefix, branch, bstart, suffix }, ls)
}

fn lower_negated_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Branch, LowerState) {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label));
    }
    BooleanExpr::Literal(false) => {}

    BooleanExpr::Ident(symbol) => {
      match ls.variables.get(&symbol).cloned() {
        Some(Var::LocalReg(register)) => {
          branch.push(Instruction::BNe(register, Register::Zero, label));
        }
        Some(Var::LocalPtrOffset(ptr,offset)) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, ptr));
            prefix.push(Instruction::LW(register, register, offset));
            branch.push(Instruction::BNe(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4));
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0));
            prefix.push(Instruction::LA(Register::T0, ptr));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4));
          }
        }
        Some(Var::LocalPtrExpr(expr)) => {
          todo!();
        }
        Some(Var::Global) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, symbol));
            prefix.push(Instruction::LW(register, register, 0));
            branch.push(Instruction::BNe(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4));
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0));
            prefix.push(Instruction::LA(Register::T0, symbol));
            prefix.push(Instruction::LW(Register::T0, Register::T0, 0));
            branch.push(Instruction::BNe(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4));
          }
        }
        _ => {
          panic!("variable not defined");
        }
      }
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (l_lhs, n0) = lower_expr(ls.clone(), *lhs);
      let (l_rhs, n1) = lower_expr(n0, *rhs);
      ls.update(n1);

      let r0 = l_lhs.register;
      let r1 = l_rhs.register;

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

      prefix.append(l_lhs.prefix);
      prefix.append(l_rhs.prefix);
      bstart.append(l_lhs.bstart);
      bstart.append(l_rhs.bstart);
      suffix.append(l_lhs.suffix);
      suffix.append(l_rhs.suffix);
    }

    BooleanExpr::Not(negated) => {
      return lower_boolean_expr(ls.clone(), *negated, label);
    }
    _ => {
      panic!("lowering failed");
    }
  }
  return (Branch { prefix, branch, bstart, suffix }, ls)
}

fn lower_expr(mut ls: LowerState, ast: Expr) -> (ExprRegister, LowerState) {
  let register;
  let mut prefix = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    Expr::Ident(p) => {
      if let Some(v) = ls.variables.get(&p) {
        match v.clone() {
          Var::LocalReg(reg) => {
            register = reg;
          }
          Var::Global => {
            register = ls.peek_register().expect("all registers are used up!");
            prefix.push(Instruction::LA(register, p));
            prefix.push(Instruction::LW(register, register, 0));
          }
          _ => {
            panic!("ptr variables in comparisons are currently unimplemented.");
          }
        }
      } else {
        panic!("variable not defined");
      }
    }
    _ => {
      panic!("lowering failed");
    }
  }

  return (ExprRegister { register, prefix, bstart, suffix }, ls);
}
