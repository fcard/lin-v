use crate::parser::*;
use crate::ast::*;
use crate::simplify::*;
use crate::machine_ast::*;
use crate::saved::*;
use crate::consts::*;
use crate::optimize::*;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Var {
  LocalReg(Register, GlobalType),
  LocalStack(i16, GlobalType),
  Global(GlobalType),
  Const(EvaluatedConstValue, GlobalType),
  Function(Symbol),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
  Var(Symbol,Var),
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
      Var::Const(_,_) => true,
      Var::Function(_) => true,
    }
  }
}

impl Value {
  fn from_expr(expr: Expr, ls: &mut LowerState) -> Self {
    match expr {
      Expr::Word(w) => Value::from_word(w),
      Expr::Ident(p) => {
        let px = ls.variables.get(&p).unwrap();
        Value::Var(p,*px)
      }
      _ => unreachable!()
    }
  }

  fn from_word(w: Word) -> Self {
    match w {
      Word::Unsigned(n) => {
        if n < 2048 {
          return Value::Immediate(n as i16);
        } else if n < 4096 {
          return Value::Immediate((n as i16) - 4096);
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
      _ => true,
    }
  }

  fn into_register(self, r: Option<Register>, result: &mut Instructions) -> Register {
    match self {
      Value::Var(_, Var::LocalReg(rt,_)) => { return rt; },
      Value::Var(_, Var::LocalStack(s,t)) => {
        match r {
          Some(reg) => {
            if t.is_byte_type() {
              result.push(Instruction::LB(reg, Register::SP, s));
            } else {
              result.push(Instruction::LW(reg, Register::SP, s));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Var(name, Var::Global(t)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name));
            if t.is_byte_type() {
              result.push(Instruction::LB(reg, reg, 0));
            } else if t.ptr_depth() == 0 {
              result.push(Instruction::LW(reg, reg, 0));
            }
            return reg;
          }
          None => unreachable!()
        }
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Word(w),_)) => {
        return Value::Word(w).into_register(r, result);
      }

      Value::Var(_, Var::Const(EvaluatedConstValue::Byte(b),_)) => {
        return Value::Immediate(b as i16).into_register(r, result);
      }

      Value::Var(_, Var::Function(name)) => {
        match r {
          Some(reg) => {
            result.push(Instruction::LA(reg, name));
            return reg;
          }
          None => unreachable!()
        }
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

      _ => todo!()
    }
  }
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
  stack: HashMap<Symbol, usize>,
  stack_size: usize,
  spill: usize,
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
         saved: HashMap<Symbol,bool>, stack: HashMap<Symbol,usize>,
         spill: usize, stack_size: usize) -> Self {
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

  fn with_register<F>(&mut self, inst: &mut Instructions, fun: F)
  where F: FnOnce(&mut Instructions, Register) {
    if let Some(rt) = self.peek_register() {
      fun(inst, rt);
    } else {
      if self.spill == 0 {
        self.spill = 1;
      }
      let k = self.stack_size as i16;
      inst.push(Instruction::SW(Register::T0, Register::SP, k));
      fun(inst, Register::T0);
      inst.push(Instruction::LW(Register::T0, Register::SP, k));
    }
  }

  fn with2_register<F>(&mut self, inst: &mut Instructions, fun: F)
  where F: FnOnce(&mut Instructions, Register, Register) {
    if let Some((rt1,rt2)) = self.peek2_register() {
      fun(inst, rt1, rt2);
    } else {
      self.spill = 2;
      let k = self.stack_size as i16;
      inst.push(Instruction::SW(Register::T0, Register::SP, k));
      inst.push(Instruction::SW(Register::T1, Register::SP, k+4));
      fun(inst, Register::T0, Register::T1);
      inst.push(Instruction::LW(Register::T0, Register::SP, k));
      inst.push(Instruction::LW(Register::T1, Register::SP, k+4));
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
  for tx in optimize(text) {
    let cr = compile_reg;
    match tx {
      Instruction::Blank => {}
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

pub fn lower(src: &str, path: &str) -> (Vec<Directive>, Vec<Instruction>, Symbol) {
  use Register::*;
  let (mut ast, symbol_map) = parse(src, PathBuf::from(path)).unwrap(); 
  eval_consts(&mut ast);
  let main = symbol_map.get("main").expect("cannot find main function");
  let (mut ast, mut symbol_n) = simplify(ast, symbol_map.len());
  let mut instructions = Instructions::new();

  find_saved(&mut ast);

  let data = ast.data;
  let text = ast.text;  
  let consts = ast.consts;  

  let mut data_res = Vec::new();

  let mut variables = HashMap::new();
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

  for const_def in consts {
    variables.insert(const_def.name, Var::Const(const_def.value.evaluated(), const_def.ctype));
  }

  for function in &text {
    variables.insert(function.name, Var::Function(function.name));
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
    let stack = function.stack.clone();
    let end = Symbol(symbol_n);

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

    let (lbody, ls) = lower_body(LowerState::new(vars, treg, sreg, end, symbol_n+1, 0, 0, saved, stack, 0, 0), body);
    symbol_n = ls.symbol_n;
    instructions.push(Instruction::Label(name));
    let n = function.saved.len() + ls.max_reg;
    let k = (function.stack_size + ls.spill*4) as i16;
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

      Statement::LetTempArray(name, Type::Stack(gt), size) => {
        let n = ls.stack.get(&name).cloned().unwrap();
        let gtp = match gt {
          GlobalType::Word(d) => GlobalType::Word(d+1),
          GlobalType::Byte(d) => GlobalType::Byte(d+1),
          GlobalType::String(d) => GlobalType::String(d+1),
        };
        ls.variables.insert(name, Var::LocalStack(n as i16, gtp));
        ls.with_register(&mut result, |r,rt| {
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

        let vix = Value::Var(index, ix);
        let vvx = Value::Var(value, vx);

        if nx.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        match nx {
          Var::LocalReg(rd, t) => {
            if vix.requires_register_to_load() || vvx.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ri = vix.into_register(Some(rt1), r);
                let rv = vvx.into_register(Some(rt2), r);
                if !t.is_byte_pointer() {
                  r.push(Instruction::SLLI(rt1, ri, 2));
                  r.push(Instruction::Add(rt1, rd, rt1));
                  r.push(Instruction::SW(rv, rt1, 0));
                } else {
                  r.push(Instruction::Add(rt1, rd, ri));
                  r.push(Instruction::SW(rv, rt1, 0));
                }
              });
            } else {
              let ri = vix.into_register(None, &mut result);
              let rv = vvx.into_register(None, &mut result);
              if let Some(rt) = ls.peek_register() {
                if !t.is_byte_pointer() {
                  result.push(Instruction::SLLI(rt, ri, 2));
                  result.push(Instruction::Add(rt, rd, rt));
                } else {
                  result.push(Instruction::Add(rt, rd, ri));
                }
                result.push(Instruction::SW(rv, rt, 0));
              } else if t.is_byte_pointer() {
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::SW(rv, rd, 0));
                result.push(Instruction::Sub(rd, rd, ri));
              } else {
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::SW(rv, rd, 0));
                result.push(Instruction::Sub(rd, rd, ri));
                result.push(Instruction::Sub(rd, rd, ri));
                result.push(Instruction::Sub(rd, rd, ri));
                result.push(Instruction::Sub(rd, rd, ri));
              }
            }
          }

          Var::LocalStack(s, t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LW(rt2, Register::SP, s));
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::Global(t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LA(rt2, name));
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          ax @ Var::Const(_,t) => {
            let vax = Value::Var(name, ax);
            ls.with2_register(&mut result, |r,rt1,rt2| {
              let ra = vax.into_register(Some(rt2), r);
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, ra, rt1));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, ra, ri));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::Function(_) => {
            panic!("cannot index function");
          }
        }
      }

      Statement::ArrayAssignmentWord(name, index, value) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();

        let vix = Value::from_word(index);
        let vvx = Value::Var(value, vx);

        if nx.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        match nx {
          Var::LocalReg(rd, t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              let ri = vix.into_register(Some(rt1), r);
              let rv = vvx.into_register(Some(rt2), r);
              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rd, rt1));
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rd, ri));
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::LocalStack(s, t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LW(rt2, Register::SP, s));
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }

          Var::Global(t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LA(rt2, name));
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, rt2, rt1));
              } else {
                r.push(Instruction::Add(rt1, rt2, ri));
              }
              let rv = vvx.into_register(Some(rt2), r);
              r.push(Instruction::sx(t, rv, rt1, 0));
            });
          }

          ax @ Var::Const(_,t) => {
            let vax = Value::Var(name, ax);
            ls.with2_register(&mut result, |r,rt1,rt2| {
              let ra = vax.into_register(Some(rt2), r);
              let ri = vix.into_register(Some(rt1), r);

              if !t.is_byte_pointer() {
                r.push(Instruction::SLLI(rt1, ri, 2));
                r.push(Instruction::Add(rt1, ra, rt1));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SW(rv, rt1, 0));
              } else {
                r.push(Instruction::Add(rt1, ra, ri));
                let rv = vvx.into_register(Some(rt2), r);
                r.push(Instruction::SB(rv, rt1, 0));
              }
            });
          }
          Var::Function(_) => {
            panic!("cannot index function");
          }
        }
      }

      Statement::ArrayToArraySubAssignmentSym(array, i, value) => {
        let ax = ls.variables.get(&array).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();
        
        let Var::LocalReg(ra,t) = ax else { panic!("lowering failed"); };
        let Var::LocalReg(rv,_) = vx else { panic!("lowering failed"); };

        if t.is_byte_pointer() {
          result.push(Instruction::SB(rv, ra, i as i16));
        } else {
          result.push(Instruction::SW(rv, ra, 4*(i as i16)));
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ident(p)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let px = ls.variables.get(&p).cloned().unwrap();

        let vpx = Value::Var(p, px);

        match nx {
          Var::LocalReg(rd,_) => {
            let rv = vpx.into_register(Some(rd), &mut result);
            if rv != rd {
              result.push(Instruction::Add(rd, rv, Register::Zero));
            }
          }
          Var::Global(t) => {
            if vpx.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let rv = vpx.into_register(Some(rt2), r);
                r.push(Instruction::LA(rt1, p));
                r.push(Instruction::sx(t, rv, rt1, 0));
              });
            } else {
              ls.with_register(&mut result, |r,rt| {
                let rv = vpx.into_register(None, r);
                r.push(Instruction::LA(rt, p));
                r.push(Instruction::sx(t, rv, rt, 0));
              });
            }
          }
          Var::LocalStack(s,t) => {
            if vpx.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt| {
                let rv = vpx.into_register(Some(rt), r);
                if t.is_byte_type() {
                  r.push(Instruction::SB(rv, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rv, Register::SP, s));
                }
              });
            } else {
              let rv = vpx.into_register(None, &mut result);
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

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::RefIndexSym(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        let ix = ls.variables.get(&index).cloned().unwrap();

        let vax = Value::Var(array, ax);
        let vix = Value::Var(index, ix);

        if ax.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        match nx {
          Var::LocalReg(rd,_) => {
            if vax.requires_register_to_load() && vix.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rd), r);
                let ri = vix.into_register(Some(rt), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::Add(rd, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt, ri, 2));
                  r.push(Instruction::Add(rd, ra, rt));
                }
              });
            } else {
              let ra = vax.into_register(Some(rd), &mut result);
              let ri = vix.into_register(Some(rd), &mut result);
              result.push(Instruction::Add(rd, ra, ri));
              if !ax.global_type().is_byte_pointer() {
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
              }
            }
          }
          Var::LocalStack(s,t) => {
            if (vax.requires_register_to_load() && vix.requires_register_to_load()) ||
               (!ax.global_type().is_byte_pointer()) {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::Add(rt1, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt1, ra, rt2));
                }
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt1, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt1, Register::SP, s));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rt), r);
                let ri = vix.into_register(Some(rt), r);
                r.push(Instruction::Add(rt, ra, ri));
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s));
                }
              });
            }
          }
          Var::Global(t) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              let ra = vax.into_register(Some(rt1), r);
              let ri = vix.into_register(Some(rt2), r);
              if ax.global_type().is_byte_pointer() {
                r.push(Instruction::Add(rt1, ra, ri));
              } else {
                r.push(Instruction::SLLI(rt2, ri, 2));
                r.push(Instruction::Add(rt1, ra, rt2));
              }
              r.push(Instruction::LA(rt2, name));
              r.push(Instruction::sx(t, rt1, rt2, 0));
            });
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::RefSym(value)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vx = ls.variables.get(&value).cloned().unwrap();

        match (nx, vx) {
          (Var::LocalReg(rd,_), Var::LocalReg(_,_)) => {
            panic!("cannot get reference to register");
          }

          (Var::LocalReg(rd,_), Var::LocalStack(s,_)) => {
            result.push(Instruction::AddI(rd, Register::SP, s));
          }

          (Var::LocalReg(rd,_), Var::Global(_)) => {
            result.push(Instruction::LA(rd, value));
          }

          (Var::Global(t), Var::LocalReg(_,_)) => {
            panic!("cannot get reference to register");
          }

          (Var::Global(t), Var::LocalStack(vs,_)) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LA(rt1, name));
              r.push(Instruction::AddI(rt2, Register::SP, vs));
              r.push(Instruction::SW(rt2, rt1, 0));
            });
          }
          (Var::Global(t), Var::Global(vt)) => {
            ls.with2_register(&mut result, |r,rt1,rt2| {
              r.push(Instruction::LA(rt1, name));
              r.push(Instruction::LA(rt2, value));
              r.push(Instruction::SW(rt2, rt1, 0));
            });
          }
          (Var::LocalStack(s,_), Var::LocalReg(rs,_)) => {
            panic!("cannot get reference to register");
          }
          (Var::LocalStack(s,_), Var::LocalStack(vs,_)) => {
            ls.with_register(&mut result, |r,rt| {
              r.push(Instruction::AddI(rt, Register::SP, vs));
              r.push(Instruction::SW(rt, Register::SP, s));
            });
          }
          (Var::LocalStack(s,_), Var::Global(vt)) => {
            ls.with_register(&mut result, |r,rt| {
              r.push(Instruction::LA(rt, name));
              r.push(Instruction::SW(rt, Register::SP, s));
            });
          }
          _ => todo!()
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, Expr::RefIndexWord(array,index)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();
        
        let vax = Value::Var(array, ax);
        let vix = Value::from_word(index);

        if ax.ptr_depth() == 0 {
          panic!("cannot index non-pointer");
        }

        match nx {
          Var::LocalReg(rd,_) => {
            if let Value::Immediate(imm) = vix {
              let ra = vax.into_register(Some(rd), &mut result);
              if ax.global_type().is_byte_pointer() {
                result.push(Instruction::AddI(rd, ra, imm));
              } else {
                result.push(Instruction::AddI(rd, ra, 4*imm));
              }

            } else if vax.requires_register_to_load() && vix.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rd), r);
                let ri = vix.into_register(Some(rt), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::Add(rd, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt, ri, 2));
                  r.push(Instruction::Add(rd, ra, rt));
                }
              });
            } else {
              let ra = vax.into_register(Some(rd), &mut result);
              let ri = vix.into_register(Some(rd), &mut result);
              result.push(Instruction::Add(rd, ra, ri));
              if !ax.global_type().is_byte_pointer() {
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
                result.push(Instruction::Add(rd, rd, ri));
              }
            }
          }
          Var::LocalStack(s,t) => {
            if let Value::Immediate(imm) = vix {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rt), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::LW(rt, ra, imm));
                } else {
                  r.push(Instruction::LW(rt, ra, 4*imm));
                }
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s));
                }
              });
            } else if (vax.requires_register_to_load() && vix.requires_register_to_load()) ||
               (!ax.global_type().is_byte_pointer()) {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::Add(rt1, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt1, ra, rt2));
                }
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt1, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt1, Register::SP, s));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rt), r);
                let ri = vix.into_register(Some(rt), r);
                r.push(Instruction::Add(rt, ra, ri));
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s));
                }
              });
            }
          }
          Var::Global(t) => {
            if let Value::Immediate(imm) = vix {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::LW(rt1, ra, imm));
                } else {
                  r.push(Instruction::LW(rt1, ra, 4*imm));
                }
                r.push(Instruction::LA(rt2, name));
                r.push(Instruction::sx(t, rt1, rt2, 0));
              });
            } else {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                if ax.global_type().is_byte_pointer() {
                  r.push(Instruction::Add(rt1, ra, ri));
                } else {
                  r.push(Instruction::SLLI(rt2, ri, 2));
                  r.push(Instruction::Add(rt1, ra, rt2));
                }
                r.push(Instruction::LA(rt2, name));
                r.push(Instruction::sx(t, rt1, rt2, 0));
              });
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
        }
      }

      Statement::Assignment(name, AssignmentOperator::Eq, value @ (Expr::IndexSym(array,_) | Expr::IndexWord(array,_))) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let ax = ls.variables.get(&array).cloned().unwrap();

        let vax = Value::Var(array, ax);
        let vix = match value {
          Expr::IndexSym(_,index) => {
            let ix = ls.variables.get(&index).cloned().unwrap();
            Value::Var(index, ix)
          }
          Expr::IndexWord(_,index) => Value::from_word(index),
          _ => unreachable!()
        };

        match nx {
          Var::LocalReg(rd,_) => {
            if let Value::Immediate(imm) = vix {
              let ra = vax.into_register(Some(rd), &mut result);
              result.push(Instruction::alx(ax.global_type(), rd, ra, imm));

            } else if vax.requires_register_to_load() && vix.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                r.push(Instruction::ix(ax.global_type(), rt2, ri));
                r.push(Instruction::Add(rd, ra, rt2));
                r.push(Instruction::lx(ax.global_type(), rd, rd, 0));
              });
            } else if vax.requires_register_to_load() || vix.requires_register_to_load() {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rt), r);
                let ri = vix.into_register(Some(rt), r);
                r.push(Instruction::ix(ax.global_type(), rd, ri));
                r.push(Instruction::Add(rd, rd, ra));
                r.push(Instruction::lx(ax.global_type(), rd, rd, 0));
              });
            } else {
              let ra = vax.into_register(None, &mut result);
              let ri = vix.into_register(None, &mut result);
              result.push(Instruction::ix(ax.global_type(), rd, ri));
              result.push(Instruction::Add(rd, rd, ra));
              result.push(Instruction::lx(ax.global_type(), rd, rd, 0));
            }
          }
          Var::LocalStack(s,t) => {
            if let Value::Immediate(imm) = vix {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(Some(rt), r);
                r.push(Instruction::alx(ax.global_type(), rt, ra, imm));
                r.push(Instruction::sx(t, rt, Register::SP, s));
              });
            } else if vax.requires_register_to_load() || vix.requires_register_to_load() {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                r.push(Instruction::ix(ax.global_type(), rt2, ri));
                r.push(Instruction::Add(rt2, ra, rt2));
                r.push(Instruction::lx(ax.global_type(), rt2, rt2, 0));
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt2, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt2, Register::SP, s));
                }
              });
            } else {
              ls.with_register(&mut result, |r,rt| {
                let ra = vax.into_register(None, r);
                let ri = vix.into_register(None, r);
                r.push(Instruction::ix(ax.global_type(), rt, ri));
                r.push(Instruction::Add(rt, ra, rt));
                r.push(Instruction::lx(ax.global_type(), rt, rt, 0));
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s));
                }
              });
            }
          }
          Var::Global(t) => {
            if let Value::Immediate(imm) = vix {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt2), r);
                r.push(Instruction::alx(ax.global_type(), rt2, ra, imm));
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::sx(t, rt2, rt1, 0));
              });
            } else {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let ra = vax.into_register(Some(rt1), r);
                let ri = vix.into_register(Some(rt2), r);
                r.push(Instruction::ix(ax.global_type(), rt2, ri));
                r.push(Instruction::Add(rt2, ra, rt2));
                r.push(Instruction::lx(ax.global_type(), rt2, rt2, 0));
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::sx(t, rt2, rt1, 0));
              });
            }
          }
          Var::Const(_,_) | Var::Function(_) => {
            panic!("cannot assign to constant");
          }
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
            Var::LocalReg(rd,_) => {
              result.push(Instruction::AddI(rd, Register::Zero, wx));
            }
            Var::Global(t) => {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::AddI(rt2, Register::Zero, wx));
                r.push(Instruction::sx(t, rt2, rt1, 0));
              });
            }
            Var::LocalStack(s,_) => {
              ls.with_register(&mut result, |r,rt| {
                r.push(Instruction::AddI(rt, Register::Zero, wx));
                r.push(Instruction::SW(rt, Register::SP, s));
              });
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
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
            Var::LocalReg(rd,_) => {
              result.push(Instruction::LUI(rd, wh));
              result.push(Instruction::AddI(rd, rd, wl));
            }
            Var::Global(t) => {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::LUI(rt2, wh));
                r.push(Instruction::AddI(rt2, rt2, wl));
                r.push(Instruction::sx(t, rt2, rt1, 0));
              });
            }
            Var::LocalStack(s,_) => {
              ls.with_register(&mut result, |r,rt| {
                r.push(Instruction::LUI(rt, wh));
                r.push(Instruction::AddI(rt, rt, wl));
                r.push(Instruction::SW(rt, Register::SP, s));
              });
            }
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
          }
        }
      }
      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Binary(lhs, op, rhs)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let vpx = Value::from_expr(*lhs, &mut ls);
        let vqx = Value::from_expr(*rhs, &mut ls);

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
              let rp = vpx.into_register(Some(rd), &mut result);
              result.push(instruction_fn(rd, rp));
            }
            Var::LocalStack(s,t) => {
              ls.with_register(&mut result, |r,rt| {
                let rp = vpx.into_register(Some(rt), r);
                r.push(instruction_fn(rt, rp));
                if t.is_byte_type() {
                  r.push(Instruction::SB(rt, Register::SP, s));
                } else {
                  r.push(Instruction::SW(rt, Register::SP, s));
                }
              });
            }
            Var::Global(t) => {
              ls.with2_register(&mut result, |r,rt1,rt2| {
                let rp = vpx.into_register(Some(rt2), r);
                r.push(instruction_fn(rt2, rp));
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::sx(t, rt2, rt1, 0));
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
                ls.with_register(&mut result, |r,rt| {
                  let rp = vpx.into_register(Some(rd), r);
                  let rq = vqx.into_register(Some(rt), r);
                  r.push(instruction_fn(rd, rp, rq));
                });
              } else {
                let rp = vpx.into_register(Some(rd), &mut result);
                let rq = vqx.into_register(Some(rd), &mut result);
                result.push(instruction_fn(rd, rp, rq));
              }
            }
            Var::LocalStack(s,t) => {
              if vpx.requires_register_to_load() && vqx.requires_register_to_load() {
                ls.with2_register(&mut result, |r,rt1,rt2| {
                  let rp = vpx.into_register(Some(rt1), r);
                  let rq = vqx.into_register(Some(rt2), r);
                  r.push(instruction_fn(rt2, rp, rq));
                  if t.is_byte_type() {
                    r.push(Instruction::SB(rt2, Register::SP, s));
                  } else {
                    r.push(Instruction::SW(rt2, Register::SP, s));
                  }
                });
              } else {
                ls.with_register(&mut result, |r,rt| {
                  let rp = vpx.into_register(Some(rt), r);
                  let rq = vqx.into_register(Some(rt), r);
                  r.push(instruction_fn(rt, rp, rq));
                  if t.is_byte_type() {
                    r.push(Instruction::SB(rt, Register::SP, s));
                  } else {
                    r.push(Instruction::SW(rt, Register::SP, s));
                  }
                });
              }
            }
            Var::Global(t) => {
              ls.with2_register(&mut result, move |r,rt1,rt2| {
                let rp = vpx.into_register(Some(rt1), r);
                let rq = vqx.into_register(Some(rt2), r);
                r.push(instruction_fn(rt2, rp, rq));
                r.push(Instruction::LA(rt1, name));
                r.push(Instruction::sx(t, rt2, rt1, 0));
              });
            } 
            Var::Const(_,_) | Var::Function(_) => {
              panic!("cannot assign to constant");
            }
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
          Var::LocalReg(rd,_) => {
            result.push(Instruction::Add(rd, reg, Register::Zero));
          }
          Var::Global(t) => {
            ls.with_register(&mut result, |r,rt| {
              r.push(Instruction::LA(rt, name));
              r.push(Instruction::sx(t, reg, rt, 0));
            });
          }
          Var::LocalStack(s,t) => {
            if t.is_byte_type() {
              result.push(Instruction::SB(reg, Register::SP, s));
            } else {
              result.push(Instruction::SW(reg, Register::SP, s));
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
        while let Some(Expr::Ident(p)) = ps.next() {
          let ax = areg.pop().expect("too many return values");
          if let Some(v) = ls.variables.get(&p).cloned() {
            match v {
              Var::LocalReg(reg,_) => {
                result.push(Instruction::Add(ax, reg, Register::Zero));
              }
              Var::Global(t) => {
                result.push(Instruction::LA(ax, p));
                if t.ptr_depth() == 0 {
                  result.push(Instruction::lx(t, ax, ax, 0));
                }
              }
              Var::LocalStack(s,t) => {
                if t.is_byte_type() {
                  result.push(Instruction::SB(ax, Register::SP, s));
                } else {
                  result.push(Instruction::SW(ax, Register::SP, s));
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

      Statement::Call(name, args) => {
        use Register::*;
        let func = ls.variables.get(&name).cloned().unwrap();
        let mut areg = vec![A7, A6, A5, A4, A3, A2, A1, A0];
        let mut itargs = args.into_iter();
        while let Some(Expr::Ident(p)) = itargs.next() {
          let ax = areg.pop().unwrap();
          match ls.variables.get(&p).cloned().unwrap() {
            Var::LocalReg(reg,_) => {
              result.push(Instruction::Add(ax, reg, Register::Zero));
            }
            Var::Global(t) => {
              result.push(Instruction::LA(ax, p));
              if t.ptr_depth() == 0 {
                result.push(Instruction::lx(t, ax, ax, 0));
              }
            }
            Var::LocalStack(s,_) => {
              result.push(Instruction::LW(ax, Register::SP, s));
            }
            px @ (Var::Const(_,_) | Var::Function(_)) => {
              Value::Var(p, px).into_register(Some(ax), &mut result);
            }
            _ => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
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
            result.push(Instruction::LA(Register::T0, name));
            result.push(Instruction::LW(Register::T0, Register::T0, 0));
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
          fx @ Var::Const(_, _) => {
            let rf = Value::Var(name, fx).into_register(Some(Register::T0), &mut result);
            result.push(Instruction::JALR(Register::RA, Register::T0, 0));
          }
        }
      }

      Statement::System(name, args) => {
        use Register::*;
        let mut areg = vec![A6, A5, A4, A3, A2, A1, A0];
        let mut itargs = args.into_iter();
        while let Some(Expr::Ident(p)) = itargs.next() {
          let ax = areg.pop().unwrap();
          match ls.variables.get(&p).cloned().unwrap() {
            Var::LocalReg(reg,_) => {
              result.push(Instruction::Add(ax, reg, Register::Zero));
            }
            Var::Global(t) => {
              result.push(Instruction::LA(ax, p));
              if t.ptr_depth() == 0 {
                result.push(Instruction::lx(t, ax, ax, 0));
              }
            }
            Var::LocalStack(s,_) => {
              result.push(Instruction::LW(ax, Register::SP, s));
            }
            px @ Var::Const(_,_) => {
              Value::Var(p, px).into_register(Some(ax), &mut result);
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
          SystemFunction::Malloc => {
            result.push(Instruction::AddI(A7, Zero, 9));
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

    BooleanExpr::ComparisonSym(lhs, op, rhs) => {
      let r0 = match ls.variables.get(&lhs) {
        Some(Var::LocalReg(r,_)) => *r,
        Some(_) => panic!("lowering failed"),
        None => panic!("variable not defined"),
      };
      let r1 = match ls.variables.get(&rhs) {
        Some(Var::LocalReg(r,_)) => *r,
        Some(_) => panic!("lowering failed"),
        None => panic!("variable not defined"),
      };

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

    BooleanExpr::ComparisonSym(lhs, op, rhs) => {
      let r0 = match ls.variables.get(&lhs) {
        Some(Var::LocalReg(r,_)) => *r,
        Some(_) => panic!("lowering failed"),
        None => panic!("variable not defined"),
      };
      let r1 = match ls.variables.get(&rhs) {
        Some(Var::LocalReg(r,_)) => *r,
        Some(_) => panic!("lowering failed"),
        None => panic!("variable not defined"),
      };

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
      return lower_boolean_expr(ls.clone(), *negated, label);
    }
    _ => {
      panic!("lowering failed");
    }
  }
  return (Branch { prefix, branch, bstart, suffix }, ls)
}

