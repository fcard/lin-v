use crate::parser::*;
use crate::ast::*;
use crate::machine_ast::*;

#[derive(Clone, Debug, PartialEq)]
enum Var {
  LocalReg(Register),
  LocalPtrExpr(Expr),
  LocalPtrOffset(Symbol,i32),
  Global,
}

#[derive(Clone, Debug, PartialEq)]
struct LowerState {
  variables: HashMap<Symbol, Var>,
  registers: Vec<Register>,
  symbol_n: usize,
  max_reg: usize,
  reg_n: usize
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
  fn new(variables: HashMap<Symbol, Var>, registers: Vec<Register>, symbol_n: usize, max_reg: usize, reg_n: usize) -> Self {
    return LowerState {
      variables,
      registers,
      symbol_n,
      max_reg,
      reg_n
    };
  }

  fn update(&mut self, ls: LowerState) {
    self.symbol_n = ls.symbol_n;
    self.max_reg = ls.max_reg;
  }

  fn peek_register(&mut self) -> Option<Register> {
    if let Some(register) = self.registers.last() {
      if self.reg_n == self.max_reg {
        self.max_reg = self.reg_n + 1;
      }
      return Some(register);
    } else {
      return None;
    }
  }

  fn pop_register(&mut self) -> Option<Register> {
    if let Some(register) = self.registers.pop() {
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
  let (ast, symbol_map) = parse(src); 
  let mut symbol_n = symbol_map.len();
  let mut instructions = Instructions::new();

  let data = ast.data;
  let text = ast.text;  

  let mut data_res = Vec::new();
  let mut text_res = Vec::new();

  let mut variables = HashMap::new();
  let registers = vec![S11, S10, S9, S8, S7, S6, S5, S4, S3, S2, S1, S0, T6, t5, T4, T3, T2, T1, T0];

  for global_def in data {
    let name = global_def.name;
    let value;

    variables.insert(name, Var::Global);

    match global_def.value {
      GlobalValue::Word(words) => {
        data_res.push(Directive::Word(name, words);
      }
      GlobalValue::Byte(bytes) => {
        data_res.push(Directive::Byte(name, bytes);
      }
      GlobalValue::String(string) => {
        data_res.push(Directive::String(name, string);
      }
    }
  }

  for function in text {
    let vars = variables.clone();
    let regs = registers.clone();
    let name = function.name;
    let args = function.args;
    let body = function.body;
    
    let (lbody, ls) = lower_body(LowerState::new(vars, regs, symbol_n, 0, 0), body);
    symbol_n = ls.symbol_n;
    instructions.append(lbody);
  }
}

pub fn lower_body(mut ls: LowerState, ast: Vec<Statement>) -> (Instructions, LowerState) {
  result = Instructions::new();
  for stmt in ast {
    match stmt {
      Statement::If(condition, body) => {
        let blabel = Symbol(ls.symbol_n);
        ls.symbol_n += 1;

        let elabel = Symbol(ls.symbol_n);
        ls.symbol_n += 1;

        let labels = BranchLabels {
          next: elabel,
          body: blabel,
          end: elabel,
        };

        let (b,n0) = lower_boolean_expr(ls.clone(), condition, labels);
        let (p,n1) = lower_body(ls.clone(), body);k
        prebody = Instructions::new();
        body = Instructions::new();
        postbody = Instructions::new();
        for bx in b {
          prebody.append(bx.prefix);
          prebody.append(bx.branch);
          body.append(bx.bstart);
          postbody.append(bx.suffix);
        }
      
        result.append(prebody);
        result.push(Instruction::Label(labels.body));
        result.append(body);
        result.append(p);
        result.push(Instruction::Label(labels.end));
        result.append(postbody);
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

#[derive(Clone,Copy,Debug)]
struct BranchLabels {
  next: Symbol,
  body: Symbol,
  end: Symbol,
}

pub fn lower_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Vec<Branch>, LowerState) {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {}
    BooleanExpr::Literal(false) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label);
    }

    BooleanExpr::Ident(symbol) => {
      match vars.get(&symbol) {
        Some(&Var::LocalReg(register)) => {
          branch.push(Instruction::BEq(register, Register::Zero, label));
        }
        Some(&Var::LocalPtrOffset(ptr,offset)) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, ptr));
            prefix.push(Instruction::LW(register, register, offset));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4);
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0);
            prefix.push(Instruction::LA(Register::T0, ptr));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0);
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4);
          }
        }
        Some(&Var::LocalPtrExpr(expr)) => {
          todo!();
        }
        Some(&Var::Global) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, symbol));
            prefix.push(Instruction::LW(register, register, 0));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4);
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0);
            prefix.push(Instruction::LA(Register::T0, symbol));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0);
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4);
          }
        }
      }
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (l_lhs, n0) = lower_expr(ls.clone(), lhs);
      let (l_rhs, n1) = lower_expr(n1, rhs);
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
      let (p,n) = lower_body(ls.clone(), body);
      ls.update(n);

      prefix.append(l_lhs.prefix);
      prefix.append(l_rhs.prefix);
      bstart.append(l_lhs.bstart);
      bstart.append(l_rhs.bstart);
      suffix.append(l_lhs.suffix);
      suffix.append(l_rhs.suffix);
    }

    BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs) => {
      
    }

    BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs) => {
      let rlabel = Symbol(ls.symbol_n);
      ls.symbol_n += 1;
      let b_lhs = lower_negated_boolean_expr(ls.clone(), lhs, rlabel);
      let b_rhs = lower_negated_boolean_expr(n0, rhs, rlabel);
      ls.update(n1);
      let mut b = Vec::new();
      b.append(b_lhs);
      b.append(b_rhs);
      return (b, Some(rlabel), ls);
    }

    BooleanExpr::Not(negated) => {
      return lower_negated_boolean_expr(ls.clone(), negated, label);
    }
  }
  return (vec![Branch { prefix, branch, bstart, suffix }], ls)
}

pub fn lower_negated_boolean_expr(mut ls: LowerState, ast: BooleanExpr, label: Symbol) -> (Vec<Branch>, Option<Symbol>, LowerState) {
  let mut prefix = Instructions::new();
  let mut branch = Instructions::new();
  let mut bstart = Instructions::new();
  let mut suffix = Instructions::new();
  match ast {
    BooleanExpr::Literal(true) => {}
    BooleanExpr::Literal(false) => {
      branch.push(Instruction::BEq(Register::Zero, Register::Zero, label);
    }

    BooleanExpr::Ident(symbol) => {
      match vars.get(&symbol) {
        Some(&Var::LocalReg(register)) => {
          branch.push(Instruction::BEq(register, Register::Zero, label));
        }
        Some(&Var::LocalPtrOffset(ptr,offset)) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, ptr));
            prefix.push(Instruction::LW(register, register, offset));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4);
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0);
            prefix.push(Instruction::LA(Register::T0, ptr));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0);
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4);
          }
        }
        Some(&Var::LocalPtrExpr(expr)) => {
          todo!();
        }
        Some(&Var::Global) => {
          if let Some(register) = ls.peek_register() {
            prefix.push(Instruction::LA(register, symbol));
            prefix.push(Instruction::LW(register, register, 0));
            branch.push(Instruction::BEq(register, Register::Zero, label));
          } else {
            prefix.push(Instruction::AddI(Register::SP, Register::SP, -4);
            prefix.push(Instruction::SW(Register::T0, Register::SP, 0);
            prefix.push(Instruction::LA(Register::T0, symbol));
            prefix.push(Instruction::LW(Register::T0, Register::T0, offset));
            branch.push(Instruction::BEq(Register::T0, Register::Zero, label));
            bstart.push(Instruction::LW(Register::T0, Register::SP, 0));
            suffix.push(Instruction::LW(Register::T0, Register::SP, 0);
            suffix.push(Instruction::AddI(Register::SP, Register::SP, 4);
          }
        }
      }
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (l_lhs, n0) = lower_expr(ls.clone(), lhs);
      let (l_rhs, n1) = lower_expr(n1, rhs);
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
      let (p,n) = lower_body(ls.clone(), body);
      ls.update(n);

      prefix.append(l_lhs.prefix);
      prefix.append(l_rhs.prefix);
      bstart.append(l_lhs.bstart);
      bstart.append(l_rhs.bstart);
      suffix.append(l_lhs.suffix);
      suffix.append(l_rhs.suffix);
    }

    BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs) => {
      let b_lhs = lower_boolean_expr(ls.clone(), lhs, label);
      let b_rhs = lower_boolean_expr(n0, rhs, label);
      ls.update(n1);
      return (vec![b_lhs, b_rhs], None, ls);
    }

    BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs) => {
      let rlabel = Symbol(ls.symbol_n);
      ls.symbol_n += 1;
      let b_lhs = lower_negated_boolean_expr(ls.clone(), lhs, rlabel);
      let b_rhs = lower_negated_boolean_expr(n0, rhs, rlabel);
      ls.update(n1);
      return (vec![b_lhs, b_rhs], Some(rlabel), ls);
    }

    BooleanExpr::Not(negated) => {
      return lower_negated_boolean_expr(ls.clone(), negated, label);
    }
  }
  return (vec![Branch { prefix, branch, bstart, suffix }], ls)
}

