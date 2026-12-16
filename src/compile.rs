use crate::parser::*;
use crate::ast::*;
use crate::simplify::*;
use crate::machine_ast::*;
use crate::saved::*;
use std::collections::HashMap;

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
  fn new(variables: HashMap<Symbol, Var>, temp_registers: Vec<Register>, saved_registers: Vec<Register>, symbol_n: usize, max_reg: usize, reg_n: usize, saved: HashMap<Symbol,bool>) -> Self {
    return LowerState {
      variables,
      temp_registers,
      saved_registers,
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
      if self.reg_n == self.max_reg {
        self.max_reg = self.reg_n + 1;
      }
      return Some(register.clone());
    } else {
      return None;
    }
  }

  fn peek2_register(&mut self) -> Option<(Register,Register)> {
    if let (Some(r0), Some(r1)) = (self.temp_registers.last(), self.temp_registers.get(self.temp_registers.len()-2)) {
      if self.reg_n >= self.max_reg - 1 {
        self.max_reg = self.reg_n + 2;
      }
      return Some((r0.clone(), r1.clone()));
    } else {
      return None;
    }
  }

  fn pop_register(&mut self, saved: bool) -> Option<Register> {
    if let Some(register) = if saved {self.saved_registers.pop()} else {self.temp_registers.pop()} {
      if self.reg_n == self.max_reg {
        self.max_reg = self.reg_n + 1;
      }
      return Some(register);
    } else {
      return None;
    }
  }
}

pub fn lower(src: &str) -> (Vec<Directive>, Vec<Instruction>) {
  use Register::*;
  let (ast, symbol_map) = parse(src).unwrap(); 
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
    let sreg = saved_registers.clone();
    let name = function.name;
    let args = function.args;
    let body = function.body;
    let mut areg = vec![A7,A6,A5,A4,A3,A2,A1,A0];
    let saved = function.saved.clone();

    for arg in args {
      vars.insert(arg, Var::LocalReg(areg.pop().unwrap()));
    }

    let (lbody, ls) = lower_body(LowerState::new(vars, treg, sreg, symbol_n, 0, 0, saved), body);
    symbol_n = ls.symbol_n;
    instructions.push(Instruction::Label(name));
    let n = function.saved.len();
    instructions.push(Instruction::AddI(SP, SP, -i16::try_from(4 * (n+1)).unwrap()));
    instructions.push(Instruction::SW(RA, SP, 0));
    for i in 0..n {
      let sx = saved_registers[11-i];
      instructions.push(Instruction::SW(sx, SP, i16::try_from(4 * (i+1)).unwrap()));
    }
    instructions.append(lbody);
  }

  return (data_res, instructions.into_iter().collect());
}

pub fn lower_body(mut ls: LowerState, ast: Vec<Statement>) -> (Instructions, LowerState) {
  let mut result = Instructions::new();
  for stmt in ast {
    match stmt {
      Statement::If(condition, body) => {
        let elabel = Symbol(ls.symbol_n);
        ls.symbol_n += 1;

        let (b,n0) = lower_boolean_expr(ls.clone(), condition, elabel);
        let (p,n1) = lower_body(ls.clone(), body);
      
        result.append(b.prefix);
        result.append(b.branch);
        result.append(b.bstart);
        result.append(p);
        result.push(Instruction::Label(elabel));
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
            use Register::*;
            match reg {
              T0|T1|T2|T3|T4|T5|T6 => ls.temp_registers.push(reg),
              S0|S1|S2|S3|S4|S5|S6|S7|S8|S9|S10|S11 => ls.saved_registers.push(reg),
              _ => panic!("invalid register in unlet")
            }
          }
          Some(_) => {
            panic!("cannot unlet non-register variable at this moment");
          }
          None => {}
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
      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Word(word)) => {
        let nx = ls.variables.get(&name).cloned().unwrap();
        let wx;
        match word {
          Word::Signed(n) => wx = i16::try_from(n).unwrap(),
          Word::Unsigned(n) => wx = i16::try_from(n).unwrap(),
        }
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
      }
      Statement::Assignment(name, AssignmentOperator::Eq, Expr::Binary(lhs, op, rhs)) => {
        let (Expr::Ident(p), Expr::Ident(q)) = (*lhs.clone(), *rhs.clone()) else {panic!("lowering failed: {:?}, {:?}", *lhs, *rhs)};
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
          _ => {
            todo!();
          }
        }
      }

      Statement::Return(Expr::Ident(p)) => {
        use Register::*;
        if let Some(v) = ls.variables.get(&p).cloned() {
          match v {
            Var::LocalReg(reg) => {
              result.push(Instruction::Add(A0, reg, Register::Zero));
            }
            Var::LocalPtrOffset(ptr,offset) => {
              result.push(Instruction::LA(A0, ptr));
              result.push(Instruction::LW(A0, A0, offset));
            }
            Var::Global => {
              result.push(Instruction::LA(A0, p));
              result.push(Instruction::LW(A0, A0, 0));
            }
            _ => {
              panic!("cannot compile with generic pointer expression at this moment");
            }
          }
          result.push(Instruction::LW(RA, SP, 0));
          let saved = vec![S11, S10, S9, S8, S7, S6, S5, S4, S3, S2, S1, S0];
          let n = ls.saved.len();
          for i in 0..n {
            let sx = saved[11-i];
            result.push(Instruction::LW(sx, SP, i16::try_from(4 * (i+1)).unwrap()));
          }
          result.push(Instruction::AddI(SP, SP, i16::try_from(4 * (n+1)).unwrap()));
          result.push(Instruction::JALR(RA, Zero, 0));
        } else {
          panic!("variable not defined");
        }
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

pub fn lower_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Branch, LowerState) {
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
    _ => {
      panic!("lowering failed");
    }
  }
  return (Branch { prefix, branch, bstart, suffix }, ls)
}

pub fn lower_negated_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Branch, LowerState) {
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

fn lower_expr(ls: LowerState, ast: Expr) -> (ExprRegister, LowerState) {
  let register;
  let prefix = Instructions::new();
  let bstart = Instructions::new();
  let suffix = Instructions::new();
  match ast {
    Expr::Ident(p) => {
      if let Some(v) = ls.variables.get(&p) {
        match v.clone() {
          Var::LocalReg(reg) => {
            register = reg;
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
