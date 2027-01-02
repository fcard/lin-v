use crate::ast::*;
use crate::return_type::{self, find_expr_type};
use std::collections::HashMap;

#[derive(Clone)]
struct Types {
  ts: return_type::Types<Type>,
  st: HashMap<Symbol, StructDef>,
  fr: HashMap<Symbol, ReturnType>,
}

impl Types {
  fn new() -> Self {
    Types { ts: return_type::Types::new(HashMap::new()), st: HashMap::new(), fr: HashMap::new() }
  }

  fn insert(&mut self, sym: Symbol, t: Type) {
    self.ts.insert(sym, t);
  }

  fn set_last_call(&mut self, f: Symbol) {
    let ft = match self.get(&f).cloned().unwrap().global_type() {
      GlobalType::Function(name, _) => name,
      GlobalType::Closure(name, _) => name,
      _ => panic!("not a callable"),
    };
    self.ts.last_call = self.ts.funcs.get(&ft).cloned().unwrap_or(ReturnType::Inconsistent);
  }

  fn contains_key(&self, sym: &Symbol) -> bool {
    self.ts.contains_key(sym)
  }

  fn get(&self, sym: &Symbol) -> Option<&Type> {
    self.ts.get(sym)
  }

  fn push(&mut self) {
    self.ts.push();
  }

  fn pop(&mut self) {
    self.ts.pop();
  }
}

const TRW: Type = Type::Reg(GlobalType::Word(0));

fn SLOC(s: Symbol) -> SymLoc {
  SymLoc(s, GlobalType::Word(0), 0)
}

fn addtype(s: SymLoc, ts: &Types) -> SymLoc {
  if s.1 == GlobalType::Unknown {
    SymLoc(s.0, ts.get(&s.0).unwrap_or(&TRW).global_type(), s.2)
  } else {
    s
  }
}

pub fn simplify(mut ast: Top, mut sn: usize) -> (Top, usize) {
  let mut new_text = Vec::new();
  let mut types = Types::new();
  for global in &ast.data {
    types.insert(global.name, Type::Global(global.gtype));
  }
  for c in &ast.consts {
    types.insert(c.name, Type::Const(c.ctype));
  }
  for (s, def) in &ast.structs {
    types.st.insert(*s, def.clone());
  }
  types.ts.structs = types.st.clone();
  for function in &ast.text {
    types.ts.insert(function.name, Type::Const(GlobalType::Function(function.name,1)));
    types.ts.funcs.insert(function.name, function.return_type.clone());
  }
  for function in ast.text {
    let mut ts = types.clone();
    for TypedSymbol(typ, arg) in &function.args {
      ts.insert(*arg, *typ);
    }
    let (nfunc, n) = simplify_function(function, &mut ts, sn);
    new_text.push(nfunc);
    sn = n;
  }
  ast.text = new_text;
  return (ast, sn);
}

fn simplify_function(mut ast: Function, ts: &mut Types, mut sn: usize) -> (Function, usize) {
  (ast.body, sn) = simplify_body(ast.body, ts, sn);
  return (ast, sn);
}

fn simplify_body(ast: Vec<Statement>, ts: &mut Types, mut sn: usize) -> (Vec<Statement>, usize) {
  let mut result = Vec::new();
  for stmt in ast {
    let (mut p,n) = simplify_statement(stmt, ts, sn);
    result.append(&mut p);
    sn = n;
  }
  return (result, sn);
}

fn simplify_statement(ast: Statement, ts: &mut Types, mut sn: usize) -> (Vec<Statement>, usize) {
  match ast {
    Statement::If(BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs), mut body, mut elsc) => {
      if elsc.is_empty() {
        return simplify_statement(Statement::If(*lhs, vec![Statement::If(*rhs, body, vec![])], vec![]), ts, sn);
      } else {
        let end = Symbol(sn);
        body.push(Statement::Goto(end));
        elsc.push(Statement::Label(end));
        let (mut stmt, n) = simplify_statement(Statement::If(*lhs, vec![Statement::If(*rhs, body, vec![])], vec![]), ts, sn+1);

        elsc.insert(0, Statement::Meta(Meta::StartScope));
        elsc.push(Statement::Meta(Meta::EndScope));
        ts.push(); let (mut etmt, n) = simplify_body(elsc, ts, n); ts.pop();
        stmt.append(&mut etmt);
        return (stmt, n);
      }
    }

    Statement::If(BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs), mut body, mut elsc) => {
      let mut new_stmt = Vec::new();
      let start = Symbol(sn);
      let end = Symbol(sn+1);
      new_stmt.append(&mut vec![
        Statement::If(*lhs, vec![Statement::Goto(start)], vec![]),
        Statement::If(*rhs, vec![Statement::Goto(start)], vec![]),
        Statement::Meta(Meta::StartScope),
      ]);
      ts.push(); let (mut etmt, n) = simplify_body(elsc, ts, sn+2); ts.pop();
      new_stmt.append(&mut etmt);
      new_stmt.append(&mut vec![
        Statement::Meta(Meta::EndScope),
        Statement::Goto(end),
        Statement::Label(start),
        Statement::Meta(Meta::StartScope),
      ]);
      ts.push(); let (mut bstmt, n) = simplify_body(body, ts, n); ts.pop();
      new_stmt.append(&mut bstmt);
      new_stmt.push(Statement::Meta(Meta::EndScope));
      new_stmt.push(Statement::Label(end));
      return simplify_body(new_stmt, ts, n);
    }

    Statement::If(BooleanExpr::Not(condition), mut body, mut elsc) => {
      match *condition {
        BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs) => {
          let mut new_stmt = Vec::new();
          let start = Symbol(sn);
          let end = Symbol(sn+1);
          new_stmt.append(&mut vec![
            Statement::If(BooleanExpr::Not(lhs), vec![Statement::Goto(start)], vec![]),
            Statement::If(BooleanExpr::Not(rhs), vec![Statement::Goto(start)], vec![]),
            Statement::Meta(Meta::StartScope),
          ]);
          new_stmt.append(&mut elsc);
          new_stmt.append(&mut vec![
            Statement::Meta(Meta::EndScope),
            Statement::Goto(end),
            Statement::Label(start),
            Statement::Meta(Meta::StartScope),
          ]);
          new_stmt.append(&mut body);
          new_stmt.push(Statement::Meta(Meta::EndScope));
          new_stmt.push(Statement::Label(end));
          return simplify_body(new_stmt, ts, sn+2);
        }
        BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs) => {
          if elsc.is_empty() {
            return simplify_statement(
              Statement::If(BooleanExpr::Not(lhs), vec![Statement::If(BooleanExpr::Not(rhs), body, vec![])], vec![]), ts, sn);
          } else {
            let end = Symbol(sn);
            body.push(Statement::Goto(end));
            elsc.push(Statement::Label(end));
            let (mut stmt, n) = simplify_statement(
              Statement::If(BooleanExpr::Not(lhs), vec![Statement::If(BooleanExpr::Not(rhs), body, vec![])], vec![]), ts, sn+1);
            elsc.insert(0, Statement::Meta(Meta::StartScope));
            elsc.push(Statement::Meta(Meta::EndScope));
            let (mut etmt, n) = simplify_body(elsc, ts, n);
            stmt.append(&mut etmt);
            return (stmt, n);
          }
        }
        condition => {
          let (cond, mut cond_stmt, n) = simplify_boolean_expr(BooleanExpr::Not(Box::new(condition)), ts, sn);
          let mut unlets = Vec::new();
          for i in sn..n {
            unlets.push(Statement::Unlet(Symbol(i)));
          }
          let mut new_stmt = Vec::new();
          let mut new_etmt = Vec::new();
          let (mut stmt, n) = simplify_body(body, ts, n);
          let (mut etmt, n) = simplify_body(elsc, ts, n);
          new_stmt.append(&mut stmt);
          new_etmt.append(&mut etmt);

          new_stmt.insert(0, Statement::Meta(Meta::StartScope));
          new_stmt.push(Statement::Meta(Meta::EndScope));
          new_etmt.insert(0, Statement::Meta(Meta::StartScope));
          new_etmt.push(Statement::Meta(Meta::EndScope));

          cond_stmt.push(Statement::If(cond, new_stmt, new_etmt));
          cond_stmt.append(&mut unlets);
          return (cond_stmt, n);
        }
      }
    }

    Statement::Block(body) => {
      return simplify_body(body, ts, sn);
    }

    Statement::If(condition, body, elsc) => {
      let (cond, mut cond_stmt, n) = simplify_boolean_expr(condition, ts, sn);
      let mut unlets = Vec::new();
      for i in sn..n {
        unlets.push(Statement::Unlet(Symbol(i)));
      }
      let mut new_stmt = unlets.clone();
      let mut new_etmt = unlets.clone();
      ts.push(); let (mut stmt, n) = simplify_body(body, ts, n); ts.pop();
      ts.push(); let (mut etmt, n) = simplify_body(elsc, ts, n); ts.pop();
      new_stmt.append(&mut stmt);
      new_etmt.append(&mut etmt);

      new_stmt.insert(0, Statement::Meta(Meta::StartScope));
      new_stmt.push(Statement::Meta(Meta::EndScope));
      new_etmt.insert(0, Statement::Meta(Meta::StartScope));
      new_etmt.push(Statement::Meta(Meta::EndScope));

      cond_stmt.push(Statement::If(cond, new_stmt, new_etmt));
      cond_stmt.append(&mut unlets);

      return (cond_stmt, n);
    }

    Statement::While(condition, mut body) => {
      let mut new_stmt = vec![Statement::Meta(Meta::StartScope), Statement::Meta(Meta::StartLoop)];
      let start = Symbol(sn);
      let end = Symbol(sn+1);
      let n = sn+2;
      //let (cond, mut cond_stmt, n) = simplify_boolean_expr(condition, ts, sn+2);
      let mut unlets = Vec::new();
      for i in (sn+2)..n {
        unlets.push(Statement::Unlet(Symbol(i)));
      }
      //new_stmt.append(&mut cond_stmt);
      new_stmt.push(Statement::If(BooleanExpr::Not(Box::new(condition.clone())), vec![Statement::Goto(end)], vec![]));
      new_stmt.push(Statement::Label(start));
      new_stmt.append(&mut body);
      new_stmt.push(Statement::If(condition, vec![Statement::Goto(start)], vec![]));
      new_stmt.push(Statement::Label(end));
      new_stmt.append(&mut unlets);
      new_stmt.push(Statement::Meta(Meta::EndLoop));
      new_stmt.push(Statement::Meta(Meta::EndScope));
      ts.push();
      let r = simplify_body(new_stmt, ts, n);
      ts.pop();
      return r;
    }

    Statement::ForInt(name, from, to, mut body) => {
      let mut new_stmt = Vec::new();
      let to_reg = Symbol(sn);
      let start = Symbol(sn+1);
      let end = Symbol(sn+2);
      let (mut from_stmt, n) = simplify_expr_with_reg(name, from, ts, sn+3);
      let (mut to_stmt, n) = simplify_expr_with_reg(to_reg, to, ts, n);
      body.push(Statement::AssignmentLoc(SLOC(name),
        Expr::Binary(Box::new(Expr::Loc(SLOC(name))),
                     BinaryOperator::Add,
                     Box::new(Expr::Word(Word::Signed(1))))));
      new_stmt.push(Statement::LetTemp(name, TRW));
      new_stmt.push(Statement::LetTemp(to_reg, TRW));
      ts.insert(name, TRW);
      ts.insert(to_reg, TRW);
      new_stmt.append(&mut from_stmt);
      new_stmt.append(&mut to_stmt);
      new_stmt.push(Statement::Label(start));
      new_stmt.push(Statement::While(
        BooleanExpr::ComparisonSym(SLOC(name), ComparisonOperator::LEq, SLOC(to_reg)), body));
      new_stmt.push(Statement::Label(end));
      new_stmt.push(Statement::Unlet(name));
      new_stmt.push(Statement::Unlet(to_reg));
      return simplify_body(new_stmt, ts, n);
    }
    Statement::Let(name, value) => {
      let (_, expr_stmt, n) = simplify_expr_let(name, value, ts, sn);
      return (expr_stmt, n);
    }
    Statement::LetMulti(names, Expr::Call(fname, args)) => {
      let (mut stmt, mut n) = simplify_body(vec![Statement::Call(*fname, args)], ts, sn);
      for i in 0..names.len() {
        let (_, mut expr_stmt, n0) = simplify_expr_let(names[i], Expr::Ret(i), ts, n);
        stmt.append(&mut expr_stmt);
        n = n0;
      }
      return (stmt, n);
    }
    Statement::LetArray(name, value, size) => {
      ts.insert(name.1, name.0.sref());
      match value {
        Expr::Array(array) => {
          let mut stmt = vec![Statement::LetTempArray(name.1, name.0, size)];
          let array_tmp = Symbol(sn);
          let array_type = name.0.global_type().sref();
          let array_tmp_e = Expr::Loc(SymLoc(array_tmp, array_type, 0));
          stmt.push(Statement::LetTemp(array_tmp, TRW));
          stmt.push(Statement::AssignmentLoc(SymLoc(array_tmp,array_type,0), array_tmp_e));
          let mut i = 0;
          let mi = if name.0.global_type().size(&ts.st) == 1 {4096} else {1024};
          let ei = Expr::Word(Word::Unsigned(4096));
          for elt in array {
            if i >= mi {
              i = 0;
              stmt.push(Statement::Assignment(LValue::Sym(array_tmp), AssignmentOperator::Add, ei.clone()));
            }
            stmt.push(Statement::ArrayToArraySubAssignment(SymLoc(array_tmp, array_type, 0), i, elt));
            i += 1;
          }
          stmt.push(Statement::Unlet(array_tmp));
          return simplify_body(stmt, ts, sn+1);
        }
        _ => todo!()
      }
    }

    Statement::LetMultiBlock(names, Expr::Call(fname, args), mut body) => {
      let (mut stmt, n) = simplify_body(vec![Statement::Call(*fname, args)], ts, sn);
      let mut newbody = vec![Statement::Meta(Meta::StartScope)];
      for i in 1..names.len() {
        newbody.push(Statement::Let(names[i], Expr::Ret(i)));
      }
      newbody.append(&mut body);
      newbody.push(Statement::Meta(Meta::EndScope));
      let (_, mut expr_stmt, n) = simplify_expr_let_block(names[0], Expr::Ret(0), newbody, ts, n);
      stmt.append(&mut expr_stmt);
      return (stmt, n);
    }

    Statement::LetBlock(name, value, mut body) => {
      body.insert(0, Statement::Meta(Meta::StartScope));
      body.push(Statement::Meta(Meta::EndScope));
      let (_, expr_stmt, n) = simplify_expr_let_block(name, value, body, ts, sn);
      return (expr_stmt, n);
    }

    Statement::ArrayToArraySubAssignment(array, i, value) => {
      let (name, mut expr_stmt, n) = simplify_expr(value, ts, sn);
      expr_stmt.push(Statement::ArrayToArraySubAssignmentLoc(array, i, name));
      expr_stmt.push(Statement::Unlet(name.0));
      return (expr_stmt, n);
    }

    Statement::DerefArrayAssignment(name, index, op, value) => {
      let p = Symbol(sn);
      let q = Symbol(sn);
      let a = Expr::Index(Box::new(Expr::LValue(Box::new(name.clone()))), Box::new(index));
      return simplify_body(vec![
        Statement::LetTemp(p, TRW),
        Statement::Assignment(name, AssignmentOperator::Eq, a),
        Statement::ArrayAssignment(LValue::Sym(p), Expr::Word(Word::Unsigned(0)), AssignmentOperator::Eq, value),
        Statement::Unlet(p),
      ],
      ts, sn+1);
    }

    Statement::ArrayAssignment(name, Expr::Loc(iloc @ SymLoc(index,_,_)), AssignmentOperator::Eq, Expr::Loc(SymLoc(vx,_,_))) => {
      let (sloc, mut stmt, n) = simplify_lvalue(name, ts, sn);
      stmt.push(Statement::ArrayAssignmentLoc(sloc, SimpleIndex::Loc(addtype(iloc,ts)), SLOC(vx)));
      return (stmt, sn);
    }

    Statement::ArrayAssignment(name, Expr::Word(w), AssignmentOperator::Eq, Expr::Loc(vloc @ SymLoc(vx,_,_))) => {
      let (sloc, mut stmt,  n) = simplify_lvalue(name, ts, sn);
      let simple_index = match w {
        Word::Unsigned(n @ 0..2048) => SimpleIndex::Immediate(n as i16),
        Word::Signed(n @ -2048..2048) => SimpleIndex::Immediate(n as i16),
        Word::Unsigned(n) => SimpleIndex::Word(n as i32),
        Word::Signed(n) => SimpleIndex::Word(n),
      };
      stmt.push(Statement::ArrayAssignmentLoc(sloc, simple_index, addtype(vloc,ts)));
      return (stmt, sn);
    }

    Statement::ArrayAssignment(name, Expr::Loc(index), AssignmentOperator::Eq, value) => {
      let vx = Symbol(sn);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+1);
      let (sloc, mut name_stmt,  n) = simplify_lvalue(name, ts, n);
      expr_stmt.append(&mut name_stmt);
      expr_stmt.push(Statement::ArrayAssignmentLoc(sloc, SimpleIndex::Loc(addtype(index,ts)), SLOC(vx)));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      return (expr_stmt, n);
    }

    Statement::ArrayAssignment(name, Expr::Word(w), AssignmentOperator::Eq, value) => {
      let simple_index = match w {
        Word::Unsigned(n @ 0..2048) => SimpleIndex::Immediate(n as i16),
        Word::Signed(n @ -2048..2048) => SimpleIndex::Immediate(n as i16),
        Word::Unsigned(n) => SimpleIndex::Word(n as i32),
        Word::Signed(n) => SimpleIndex::Word(n),
      };
      let vx = Symbol(sn);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+1);
      let (sloc, mut name_stmt,  n) = simplify_lvalue(name, ts, n);
      expr_stmt.append(&mut name_stmt);
      expr_stmt.push(Statement::ArrayAssignmentLoc(sloc, simple_index, SLOC(vx)));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      return (expr_stmt, n);
    }

    Statement::ArrayAssignment(name, index, AssignmentOperator::Eq, value) => {
      let vx = Symbol(sn);
      let ix = Symbol(sn+1);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+2);
      let (mut indx_stmt, n) = simplify_expr_with_reg(ix, index, ts, n);
      let (sloc, mut name_stmt,  n) = simplify_lvalue(name, ts, n);
      expr_stmt.append(&mut indx_stmt);
      expr_stmt.append(&mut name_stmt);
      expr_stmt.push(Statement::ArrayAssignmentLoc(
        sloc, SimpleIndex::Loc(SLOC(ix)), SLOC(vx)));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.insert(0, Statement::LetTemp(ix, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      expr_stmt.push(Statement::Unlet(ix));
      return (expr_stmt, n);
    }

    Statement::Assignment(name, AssignmentOperator::Eq, value) => {
      let (_, expr_stmt, n) = simplify_expr_with_lvalue(name, value, ts, sn);
      return (expr_stmt, n);
    }

    Statement::Assignment(name, op, value) => {
      let binop = match op {
        AssignmentOperator::Add => BinaryOperator::Add,
        AssignmentOperator::Sub => BinaryOperator::Sub,
        AssignmentOperator::Mul => BinaryOperator::Mul,
        AssignmentOperator::Div => BinaryOperator::Div,
        AssignmentOperator::LSh => BinaryOperator::LSh,
        AssignmentOperator::RSh => BinaryOperator::RSh,
        AssignmentOperator::Or  => BinaryOperator::Or,
        AssignmentOperator::And => BinaryOperator::And,
        _ => unreachable!()
      };
      if let LValue::Dot(ll,_) = name.clone() && ll.type_of(&ts.ts, &ts.st).ptr_depth() == 1 {
        let v = Expr::Binary(Box::new(Expr::LValue(Box::new(name.clone()))), binop, Box::new(value));
        return simplify_body(vec![Statement::Assignment(name, AssignmentOperator::Eq, v)], ts, sn);
      } else {
        let (symloc, mut stmt, n) = simplify_lvalue(name.clone(), ts, sn);
        let v = Expr::Binary(Box::new(Expr::Loc(symloc)), binop, Box::new(value));
        let (mut expr_stmt, n) = simplify_body(vec![Statement::Assignment(name, AssignmentOperator::Eq, v)], ts, n);
        stmt.append(&mut expr_stmt);
        return (stmt, n);
      }
    }
    Statement::Return(values) => {
      let mut expr_stmt = Vec::new();
      let mut exprs = Vec::new();
      let mut unlets = Vec::new();
      for value in values {
        let sym = Symbol(sn);
        let (mut stmt, n) = simplify_expr_with_reg(sym, value, ts, sn+1);
        expr_stmt.push(Statement::LetTemp(sym, TRW));
        exprs.push(Expr::Loc(SLOC(sym)));
        unlets.push(Statement::Unlet(sym));
        expr_stmt.append(&mut stmt);
        sn = n;
      }
      expr_stmt.push(Statement::Return(exprs));
      expr_stmt.append(&mut unlets);
      return (expr_stmt, sn);
    }
    Statement::Call(expr, args) => {
      let mut new_stmt = Vec::new();
      let mut new_expr = Vec::new();
      let pn = sn;
      let (sloc, mut func_stmt, n) = simplify_expr(expr, ts, sn);
      sn = n;
      new_stmt.append(&mut func_stmt);
      for arg in args {
        let (expr, mut expr_stmt, n) = simplify_expr(arg, ts, sn);
        new_stmt.append(&mut expr_stmt);
        new_expr.push(Expr::Loc(expr));
        sn = n;
      }
      ts.set_last_call(sloc.0);
      new_stmt.push(Statement::CallLoc(sloc, new_expr));
      for i in pn..sn {
        new_stmt.push(Statement::Unlet(Symbol(i)));
      }
      return (new_stmt, sn);
    }
    Statement::System(name, args) => {
      let mut new_stmt = Vec::new();
      let mut new_expr = Vec::new();
      let pn = sn;
      for arg in args {
        let (expr, mut expr_stmt, n) = simplify_expr(arg, ts, sn);
        new_stmt.append(&mut expr_stmt);
        new_expr.push(Expr::Loc(expr));
        sn = n;
      }
      new_stmt.push(Statement::System(name, new_expr));
      for i in pn..sn {
        new_stmt.push(Statement::Unlet(Symbol(i)));
      }
      return (new_stmt, sn);
    }
    a => {
      return (vec![a], sn);
    }
  }
}

fn simplify_boolean_expr(ast: BooleanExpr, ts: &mut Types, sn: usize) -> (BooleanExpr, Vec<Statement>, usize) {
  match ast {
    BooleanExpr::Loc(symloc @ SymLoc(name,t,offset)) => {
      if let Some(Type::Stack(_)|Type::Global(_)) = ts.get(&name) {
        let mut p = Symbol(sn);
        let mut stmt = vec![
          Statement::LetTemp(p, TRW),
          Statement::AssignmentLoc(SLOC(p), Expr::Loc(addtype(symloc,ts)))
        ];
        return (BooleanExpr::Loc(SLOC(p)), stmt, sn+1);
      } else {
        return (BooleanExpr::Loc(addtype(symloc,ts)), vec![], sn);
      }
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (blhs, mut blhs_stmt, n) = simplify_expr(*lhs, ts, sn);
      let (brhs, mut brhs_stmt, n) = simplify_expr(*rhs, ts, n);
      blhs_stmt.append(&mut brhs_stmt);
      return (BooleanExpr::ComparisonSym(blhs, op, brhs), blhs_stmt, n);
    }

    BooleanExpr::Chain(lhs, op, rhs) => {
      let (blhs, mut blhs_stmt, n) = simplify_boolean_expr(*lhs, ts, sn);
      let (brhs, mut brhs_stmt, n) = simplify_boolean_expr(*rhs, ts, n);
      blhs_stmt.append(&mut brhs_stmt);
      return (BooleanExpr::Chain(Box::new(blhs), op, Box::new(brhs)), blhs_stmt, n);
    }

    BooleanExpr::Not(negated) => {
      let new_condition = match *negated {
        BooleanExpr::Loc(s) => {
          return (BooleanExpr::Not(Box::new(BooleanExpr::Loc(addtype(s,ts)))), vec![], sn);
        }
        BooleanExpr::Literal(b) => {
          BooleanExpr::Literal(!b)
        }
        BooleanExpr::Not(b) => {
          *b
        }
        BooleanExpr::ComparisonSym(lhs, op, rhs) => {
          let nop = negate_cmp_op(op);
          BooleanExpr::ComparisonSym(lhs, nop, rhs)
        }
        BooleanExpr::Comparison(lhs, op, rhs) => {
          let nop = negate_cmp_op(op);
          BooleanExpr::Comparison(lhs, nop, rhs)
        }
        BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs) => {
          BooleanExpr::Chain(
            Box::new(BooleanExpr::Not(lhs)),
            BooleanChainOperator::Or,
            Box::new(BooleanExpr::Not(rhs)))
        }
        BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs) => {
          BooleanExpr::Chain(
            Box::new(BooleanExpr::Not(lhs)),
            BooleanChainOperator::And,
            Box::new(BooleanExpr::Not(rhs)))
        }
      };
      return simplify_boolean_expr(new_condition, ts, sn);
    }
    a => {
      return (a, vec![], sn);
    }
  }
}

fn negate_cmp_op(op: ComparisonOperator) -> ComparisonOperator {
  match op {
    ComparisonOperator::Eq  => ComparisonOperator::NEq,
    ComparisonOperator::NEq => ComparisonOperator::Eq,
    ComparisonOperator::Lt  => ComparisonOperator::GEq,
    ComparisonOperator::LEq => ComparisonOperator::Gt,
    ComparisonOperator::Gt  => ComparisonOperator::LEq,
    ComparisonOperator::GEq => ComparisonOperator::Lt,
  }
}

fn simplify_expr(ast: Expr, ts: &mut Types, sn: usize) -> (SymLoc, Vec<Statement>, usize) {
  if let Expr::Loc(s) = ast {
    return (addtype(s,ts), vec![], sn);
  } else if let Expr::LValue(lv) = ast {
    if let Some((symloc, Option::None)) = simplify_simple_lvalue(*lv.clone(), ts) {
      return (symloc, vec![], sn);
    } else {
      let p = Symbol(sn);
      let mut k0 = Vec::new();
      let t = Type::Reg(lv.type_of(&ts.ts, &ts.st).global_type());
      let (mut k, n) = simplify_expr_with_reg(p, Expr::LValue(lv), ts, sn+1);
      ts.insert(p, t);
      k0.push(Statement::LetTemp(p, t));
      k0.append(&mut k);
      return (SymLoc(p, t.global_type(), 0), k0, n);
    }
  } else {
    let p = Symbol(sn);
    let mut k0 = Vec::new();
    let gtype = find_expr_type(&ast, &ts.ts);
    let (mut k, n) = simplify_expr_with_reg(p, ast, ts, sn+1);
    k0.push(Statement::LetTemp(p, Type::Reg(gtype)));
    k0.append(&mut k);
    ts.insert(p, Type::Reg(gtype));
    return (SymLoc(p, gtype, 0), k0, n);
  }
}

fn simplify_expr_with_reg(name: Symbol, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  let gt = ts.get(&name).unwrap_or(&TRW).global_type();
  simplify_expr_with_fn(Box::new(move |a| Statement::AssignmentLoc(SymLoc(name,gt,0), a)), ast, ts, sn)
}

fn simplify_expr_with_loc(loc: SymLoc, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  simplify_expr_with_fn(Box::new(move |a| Statement::AssignmentLoc(loc, a)), ast, ts, sn)
}

fn simplify_expr_with_index(name: Symbol, index: SimpleIndex, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  let gt = ts.get(&name).unwrap().global_type();
  let f = Box::new(move |a| {
    match a {
      Expr::Loc(s) => {
        Statement::ArrayAssignmentLoc(SymLoc(name, gt, 0), index, s)
      }
      _ => panic!("lowering failed")
    }
  });
  simplify_expr_with_fn(f, ast, ts, sn)
}

fn simplify_expr_with_loc_and_index(loc: SymLoc, index: SimpleIndex, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  let f = Box::new(move |a| {
    match a {
      Expr::Loc(s) => {
        Statement::ArrayAssignmentLoc(loc, index, s)
      }
      _ => panic!("lowering failed")
    }
  });
  simplify_expr_with_fn(f, ast, ts, sn)
}

fn simplify_expr_with_loc_reffield(loc: SymLoc, offset: i16, t: GlobalType, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  let f = Box::new(move |a| {
    match a {
      a @ (Expr::Loc(_) | Expr::Word(_) | Expr::LocIndex(_,_)) => {
        Statement::AssignmentRefField(loc, offset, t, a)
      }
      a => {
         let s = Symbol(sn);
         Statement::Block(vec![
           Statement::LetTemp(s, Type::Reg(t)),
           Statement::AssignmentLoc(SymLoc(s,t,0), a),
           Statement::AssignmentRefField(loc, offset, t, Expr::Loc(SymLoc(s,t,0)))
         ])
      }
    }
  });
  ts.insert(Symbol(sn), Type::Reg(t));
  simplify_expr_with_fn(f, ast, ts, sn+1)
}

fn simplify_expr_with_fn(f: Box<dyn FnOnce(Expr) -> Statement>, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  match ast {
    Expr::Binary(lhs, op, rhs) => {
      match (*lhs, *rhs) {
        (Expr::Word(ln), Expr::Word(rn)) => {
          let a = Expr::Binary(Box::new(Expr::Word(ln)), op, Box::new(Expr::Word(rn)));
          return (vec![f(a)], sn);
        }

        (Expr::Loc(ln), Expr::Loc(rn)) => {
          let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(addtype(rn,ts))));
          return (vec![f(a)], sn);
        }

        (Expr::Loc(ln), Expr::Word(rn)) => {
          match op {
            BinaryOperator::Add => {
              let cmp = match rn {
                Word::Signed(n) => n > 2047 || n < -2048,
                Word::Unsigned(n) => n > 4096
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(SLOC(p))));
                let b = vec![f(a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Word(rn)));
                return (vec![f(a)], sn);
              }
            }
            BinaryOperator::Sub => {
              let (cmp, w) = match rn {
                Word::Signed(n) => (n > 2048 || n < -2047, Word::Signed(-n)),
                Word::Unsigned(n) => (n > 2048, Word::Signed(-(i32::try_from(n).unwrap())))
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(SLOC(p))));
                let b = vec![f(a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), BinaryOperator::Add, Box::new(Expr::Word(w)));
                return (vec![f(a)], sn);
              }
            }
            BinaryOperator::LSh | BinaryOperator::RSh => {
              let cmp = match rn {
                Word::Signed(n) => n > 31 || n < 0,
                Word::Unsigned(n) => n > 31
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(SLOC(p))));
                let b = vec![f(a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Word(rn)));
                return (vec![f(a)], sn);
              }
            }
            _ => {
              let p = Symbol(sn);
              let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(SLOC(p))));
              let b = vec![f(a)];
              let i = TypedSymbol(TRW, p);
              let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
              return (x,y);
            }
          }
        }
        
        (Expr::Word(ln), Expr::Loc(rn)) => {
          if op == BinaryOperator::Add {
            let a = Expr::Binary(Box::new(Expr::Loc(addtype(rn,ts))), op, Box::new(Expr::Word(ln)));
            return (vec![f(a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Binary(Box::new(Expr::Loc(SLOC(p))), op, Box::new(Expr::Loc(addtype(rn,ts))));
            let b = vec![f(a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, Expr::Word(ln), b, ts, sn+1);
            return (x,y);
          }
        }

        (Expr::Loc(ln), r) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Loc(addtype(ln,ts))), op, Box::new(Expr::Loc(SLOC(p))));
          let b = vec![f(a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, r, b, ts, sn+1);
          return (x,y);
        }

        (l, Expr::Loc(rn)) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Loc(SLOC(p))), op, Box::new(Expr::Loc(addtype(rn,ts))));
          let b = vec![f(a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, l, b, ts, sn+1);
          return (x,y);
        }

        (l,r) => {
          let p0 = Symbol(sn);
          let p1 = Symbol(sn+1);
          let a = Expr::Binary(Box::new(Expr::Loc(SLOC(p0))), op, Box::new(Expr::Loc(SLOC(p1))));
          let i0 = TypedSymbol(TRW, p0);
          let i1 = TypedSymbol(TRW, p1);
          let b0 = vec![f(a)];
          let b1 = vec![Statement::LetBlock(i0, l, b0)];
          let (_,x,y) = simplify_expr_let_block(i1, r, b1, ts, sn+2);
          return (x,y);
        }
      }
    }
    Expr::Unary(UnaryOperator::Neg, rhs) => {
      match *rhs {
        rhs @ Expr::Loc(_) => {
          let a = Expr::Unary(UnaryOperator::Neg, Box::new(rhs));
          return (vec![f(a)], sn);
        }

        rhs @ Expr::Word(Word::Signed(n)) => {
          if n < 2048 && n > -2047 {
            let a = Expr::Unary(UnaryOperator::Neg, Box::new(rhs));
            return (vec![f(a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Unary(UnaryOperator::Neg, Box::new(Expr::Loc(SLOC(p))));
            let b = vec![f(a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
            return (x,y);
          }
        }
        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::Neg, Box::new(Expr::Loc(SLOC(p))));
          let b = vec![f(a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
          return (x,y);
        }
      }
    }
    Expr::Unary(UnaryOperator::BNot, rhs) => {
      match *rhs {
        rhs @ Expr::Loc(_) => {
          let a = Expr::Unary(UnaryOperator::BNot, Box::new(rhs));
          return (vec![f(a)], sn);
        }

        rhs @ Expr::Word(Word::Signed(n)) => {
          if (!n) <= 2047 && (!n) >= -2048 {
            let a = Expr::Word(Word::Signed(!n));
            return (vec![f(a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Unary(UnaryOperator::BNot, Box::new(Expr::Loc(SLOC(p))));
            let b = vec![f(a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
            return (x,y);
          }
        }

        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::BNot, Box::new(Expr::Loc(SLOC(p))));
          let b = vec![f(a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
          return (x,y);
        }
      }
    }

    Expr::Closure(name) => {
      let temp0 = Symbol(sn);
      let temp1 = Symbol(sn+1);
      let size_of = Expr::SizeOf(GlobalType::Struct(name,0));
      let malloc = Expr::Malloc(Box::new(size_of));
      let mut stmt = vec![
        Statement::Let(TypedSymbol(Type::Reg(GlobalType::Struct(name,1)), temp0), malloc),
      ];
      let st = ts.st.get(&name).unwrap();
      for fieldname in &st.field_order {
        let field  = st.fields.get(fieldname).unwrap();
        let symloc = SymLoc(*fieldname, field.gtype, 0);
        let lvalue = LValue::Dot(Box::new(LValue::Sym(temp0)), *fieldname);
        let rvalue = Expr::Loc(symloc);
        stmt.push(Statement::Assignment(lvalue, AssignmentOperator::Eq, rvalue));
      }
      let cmalloc = Expr::Malloc(Box::new(Expr::Word(Word::Unsigned(8))));
      let cindex0 = Expr::Word(Word::Unsigned(0));
      let cindex1 = Expr::Word(Word::Unsigned(1));
      let cvalue0 = Expr::Loc(SymLoc(name, GlobalType::Word(1), 0));
      let cvalue1 = Expr::Loc(SymLoc(temp0, GlobalType::Struct(name,1), 0));
      stmt.push(Statement::Let(TypedSymbol(Type::Reg(GlobalType::Word(1)), temp1), cmalloc));
      stmt.push(Statement::ArrayAssignment(LValue::Sym(temp1), cindex0, AssignmentOperator::Eq, cvalue0));
      stmt.push(Statement::ArrayAssignment(LValue::Sym(temp1), cindex1, AssignmentOperator::Eq, cvalue1));
      stmt.push(f(Expr::Loc(SymLoc(temp1, GlobalType::Word(1), 0))));
      stmt.push(Statement::Unlet(temp0));
      stmt.push(Statement::Unlet(temp1));
      return simplify_body(stmt, ts, sn+2);
    }

    Expr::Malloc(size) => {
      let (mut stmt, n) = simplify_body(vec![Statement::System(SystemFunction::Malloc, vec![*size])], ts, sn);
      stmt.push(f(Expr::Ret(0)));
      return (stmt, n);
    }

    Expr::SizeOf(gtype) => {
      let stmt = vec![f(Expr::Word(Word::Unsigned(gtype.size(&ts.st) as u32)))];
      return (stmt, sn);
    }

    Expr::Call(fname, args) => {
      let (mut stmt, n) = simplify_body(vec![Statement::Call(*fname, args)], ts, sn);
      stmt.push(f(Expr::Ret(0)));
      return (stmt, n);
    }

    Expr::Index(expr, index) => {
      let symloc;
      let sindex;
      let mut k0;
      let mut n;

      if let Expr::LValue(elv) = *expr {
        if let Some((s, Some(i))) = simplify_simple_lvalue(LValue::Index(elv.clone(), *index.clone()), ts) {
          symloc = s;
          sindex = i;
          return (vec![f(Expr::LocIndex(symloc, sindex))], sn);
        } else {
          (symloc, k0, n) = simplify_expr(Expr::LValue(elv), ts, sn);
        }
      } else {
        (symloc, k0, n) = simplify_expr(*expr, ts, sn);
      }
          
      if let Some(i) = simplify_simple_index(*index.clone(), ts) {
        sindex = i;
      } else {
        let (i, mut k1, n0) = simplify_expr(*index, ts, n);
        n = n0; 
        sindex = SimpleIndex::Loc(i);
        k0.append(&mut k1);
      }
      k0.push(f(Expr::LocIndex(symloc, sindex)));
      return (k0, n);
    }

    Expr::Reference(p) => {
      let (ex, mut stmt, p, n) = simplify_lvalue_ref(*p, ts, sn);
      stmt.push(f(ex));
      for q in p {
        stmt.push(Statement::Unlet(q));
      }
      return (stmt, n);
    }

    Expr::RefIndex(p, index) => {
      let g = Box::new(move |a| {
        if let Expr::LocIndex(q, i) = a {
          f(Expr::RefLocIndex(q, i))
        } else {
          panic!("lowering failed")
        }
      });
      return simplify_expr_with_fn(g, Expr::Index(Box::new(Expr::LValue(p)), index), ts, sn);
    }

    Expr::LValue(lvalue) => {
      match *lvalue {
        LValue::Sym(name) => {
          let gt = ts.get(&name).unwrap().global_type();
          return simplify_expr_with_fn(f, Expr::Loc(SymLoc(name, gt, 0)), ts, sn);
        }
        LValue::Index(ll, index) => {
          return simplify_expr_with_fn(f, Expr::Index(Box::new(Expr::LValue(ll)), Box::new(index)), ts, sn);
        }
        LValue::Dot(ll, field) => {
          let mut tsc = ts.clone();
          let g = Box::new(move |a| {
            match a {
              Expr::Loc(SymLoc(p,t,offset)) => {
                let fd = t.getfield(field, &tsc.st);
                if t.ptr_depth() == 1 {
                  return f(Expr::RefField(SymLoc(p,t,offset), fd.offset, fd.gtype));
                } else {
                  return f(Expr::Loc(SymLoc(p,fd.gtype,fd.offset+offset)));
                }
              }
              Expr::LocIndex(SymLoc(p,t,offset), index) => {
                let fd = t.getfield(field, &tsc.st);
                let sym = Symbol(sn);
                let rloc = SymLoc(sym, t, 0);
                let block = Statement::Block(vec![
                  Statement::LetTemp(sym, Type::Reg(t)),
                  Statement::AssignmentLoc(rloc, Expr::RefLocIndex(SymLoc(p,t,offset), index)),
                  f(Expr::RefField(rloc, fd.offset, fd.gtype)),
                  Statement::Unlet(sym),
                ]);
                return block;
              }
              Expr::LValue(lv) => {
                if let Some((symloc, index)) = simplify_simple_lvalue(LValue::Dot(lv.clone(), field), &mut tsc) {
                  if let Some(ix) = index {
                    return f(Expr::LocIndex(symloc, ix));
                  } else {
                    return f(Expr::Loc(symloc));
                  }
                } else {
                  panic!("lowering failed")
                }
              }
              Expr::RefField(SymLoc(p,pt,po), fo, ft) => {
                let fd = ft.getfield(field, &tsc.st);
                let sym = Symbol(sn);
                if ft.ptr_depth() == 1 {
                  let rloc = SymLoc(sym, ft, 0);
                  let block = Statement::Block(vec![
                    Statement::LetTemp(sym, Type::Reg(ft)),
                    Statement::AssignmentLoc(rloc, Expr::RefField(SymLoc(p,pt,po), fo, ft)),
                    f(Expr::RefField(rloc, fd.offset, fd.gtype)),
                    Statement::Unlet(sym),
                  ]);
                  return block;
                } else {
                  let rloc = SymLoc(sym, ft.sref(), 0);
                  let block = Statement::Block(vec![
                    Statement::LetTemp(sym, Type::Reg(ft.sref())),
                    Statement::AssignmentLoc(rloc, Expr::RefRefField(SymLoc(p,pt,po), fo, ft)),
                    f(Expr::RefField(rloc, fd.offset, fd.gtype)),
                    Statement::Unlet(sym),
                  ]);
                  return block;
                }
              }
              a => {
                panic!("lowering failed: {:?}", a)
              }
            }
          });
          let (k, n) = simplify_expr_with_fn(g, Expr::LValue(ll), ts, sn+2);
          update_types(&k, ts);
          return (k, n);
        }
      }
    }

    Expr::Loc(a @ SymLoc(name, GlobalType::Unknown, offset)) => {
      return (vec![f(Expr::Loc(addtype(a,ts)))], sn);
    }

    a => {
      return (vec![f(a)], sn);
    }
  }
}

fn update_types(k: &Vec<Statement>, ts: &mut Types) {
  for stmt in k {
    match stmt {
      Statement::LetTemp(n, t) => {
        ts.insert(*n, *t);
      }
      Statement::Block(k1) => {
        update_types(k1, ts);
      }
      _ => {}
    }
  }
}

fn find_func_type(ot: Type, ast: &Expr, ts: &mut Types) -> Type {
  let t = match ot.global_type() {
    GlobalType::Unknown | GlobalType::Closure(Symbol(0), _) | GlobalType::Function(Symbol(0), _) =>
       match find_expr_type(ast, &ts.ts) {
          GlobalType::Unknown | GlobalType::Closure(Symbol(0), _) | GlobalType::Function(Symbol(0), _) => ot.global_type(),
          f @ (GlobalType::Closure(_, _) | GlobalType::Function(_, _)) => f,
          _ => ot.global_type(),
         
       }
    _ => ot.global_type(),
  };
  let tt = match ot {
    Type::Reg(_) => Type::Reg(t),
    Type::Stack(_) => Type::Stack(t),
    _ => unreachable!()
  };
  return tt;
}

fn simplify_expr_let_block(name: TypedSymbol, ast: Expr, body: Vec<Statement>, ts: &mut Types, sn: usize)
  -> (Symbol, Vec<Statement>, usize) {
  let tt = find_func_type(name.0, &ast, ts);
  let mut k0 = Vec::new();
  let (mut m, n) = simplify_expr_with_reg(name.1, ast, ts, sn);
  ts.insert(name.1, tt);
  let (mut k, n) = simplify_body(body, ts, n);
  k0.push(Statement::LetTemp(name.1, tt));
  k0.append(&mut m);
  k0.append(&mut k);
  k0.push(Statement::Unlet(name.1));
  return (name.1, k0, n);
}

fn simplify_expr_let(name: TypedSymbol, ast: Expr, ts: &mut Types, sn: usize) -> (Symbol, Vec<Statement>, usize) {
  let mut k0 = Vec::new();
  let tt = find_func_type(name.0, &ast, ts);
  let (mut k, n) = simplify_expr_with_reg(name.1, ast, ts, sn);
  k0.push(Statement::LetTemp(name.1, tt));
  k0.append(&mut k);
  ts.insert(name.1, tt);
  return (name.1, k0, n);
}

fn simplify_expr_with_lvalue(lvalue: LValue, ast: Expr, ts: &mut Types, sn: usize) -> (SymLoc, Vec<Statement>, usize) {
  if let Some((symloc, index)) = simplify_simple_lvalue(lvalue.clone(), ts) {
    if let Some(ix) = index {
      let (expr_stmt, n) = simplify_expr_with_loc_and_index(symloc, ix, ast, ts, sn);
      return (symloc, expr_stmt, n);
    } else {
      let (expr_stmt, n) = simplify_expr_with_loc(symloc, ast, ts, sn);
      return (symloc, expr_stmt, n);
    }
  } else {
    match lvalue {
      LValue::Index(ll, index) => {
        if let Some(sindex) = simplify_simple_index(index.clone(), ts) {
          let (symloc, mut k, n) = simplify_expr(Expr::LValue(ll), ts, sn);
          let (mut expr_stmt, n) = simplify_expr_with_loc_and_index(symloc, sindex, ast, ts, n);
          k.append(&mut expr_stmt);
          return (symloc, k, n);
          
        } else if let Some((symloc, Option::None)) = simplify_simple_lvalue(*ll.clone(), ts) {
          let (sindex, mut k, n) = simplify_expr(index, ts, sn);
          let (mut expr_stmt, n) = simplify_expr_with_loc_and_index(symloc, SimpleIndex::Loc(sindex), ast, ts, n);
          k.append(&mut expr_stmt);
          return (symloc, k, n);
        } else {
          let (symloc, mut p, n) = simplify_expr(Expr::LValue(ll), ts, sn);
          let (sindex, mut q, n) = simplify_expr(index, ts, n);
          let (mut expr_stmt, n) = simplify_expr_with_loc_and_index(symloc, SimpleIndex::Loc(sindex), ast, ts, n);
          p.append(&mut q);
          p.append(&mut expr_stmt);
          return (symloc, p, n);
        }
      }
      LValue::Dot(ll, field) => {
        if let Some((SymLoc(name, gt, offset), Some(index))) = simplify_simple_lvalue(*ll.clone(), ts) {
          let ff = gt.getfield(field, &ts.st);
          let refsym = Symbol(sn);
          let refloc = SymLoc(refsym, gt, 0);
          let symloc = SymLoc(name, gt, offset);
          let mut p = vec![
            Statement::LetTemp(refsym, Type::Reg(gt)),
            Statement::AssignmentLoc(refloc, Expr::RefLocIndex(symloc, index)),
          ];
          let (mut expr_stmt, n) = simplify_expr_with_loc_reffield(refloc, ff.offset, ff.gtype, ast, ts, sn+1);
          p.append(&mut expr_stmt);
          p.push(Statement::Unlet(refsym));
          ts.insert(refsym, Type::Reg(gt));
          return (symloc, p, n);
        } else {
          let (SymLoc(name, gt, offset), mut p, n) = simplify_expr(Expr::LValue(ll.clone()), ts, sn);
          if gt.ptr_depth() == 1 {
            let ff = gt.getfield(field, &ts.st);
            let symloc = SymLoc(name, gt, offset);
            let (mut expr_stmt, n) = simplify_expr_with_loc_reffield(symloc, ff.offset, ff.gtype, ast, ts, n);
            p.append(&mut expr_stmt);
            return (symloc, p, n);
          } else {
            let (SymLoc(name, gt, offset), mut p, n) = simplify_expr(Expr::Reference(ll), ts, sn);
            let ff = gt.getfield(field, &ts.st);
            let symloc = SymLoc(name, gt, offset);
            let (mut expr_stmt, n) = simplify_expr_with_loc_reffield(symloc, ff.offset, ff.gtype, ast, ts, n);
            p.append(&mut expr_stmt);
            return (symloc, p, n);
          }
        }
      }
      _ => unreachable!()
    }
  }
}

fn simplify_simple_index(ast: Expr, ts: &mut Types) -> Option<SimpleIndex> {
  match ast {
    Expr::Word(w) => {
      let simple_index = match w {
        Word::Unsigned(n) if n < 2048 => SimpleIndex::Immediate(n as i16),
        Word::Signed(n) if n < 2048 && n >= -2048 => SimpleIndex::Immediate(n as i16),
        Word::Unsigned(n) => SimpleIndex::Word(n as i32),
        Word::Signed(n) => SimpleIndex::Word(n),
      };
      return Some(simple_index);
    }
    Expr::Loc(iloc) => {
      return Some(SimpleIndex::Loc(addtype(iloc,ts)));
    }
    Expr::LValue(li) => {
      if let Some((iloc, Option::None)) = simplify_simple_lvalue(*li, ts) {
        return Some(SimpleIndex::Loc(iloc));
      } else {
        return None;
      }
    }
    _ => {
      return None;
    }
  }
}

fn simplify_lvalue(lvalue: LValue, ts: &mut Types, sn: usize) -> (SymLoc, Vec<Statement>, usize) {
  if let Some((symloc, Option::None)) = simplify_simple_lvalue(lvalue.clone(), ts) {
    return (symloc, vec![], sn);
  } else {
    return simplify_expr(Expr::LValue(Box::new(lvalue)), ts, sn);
  }
}

fn simplify_lvalue_ref(lvalue: LValue, ts: &mut Types, sn: usize) -> (Expr, Vec<Statement>, Vec<Symbol>, usize) {
  match lvalue {
    LValue::Sym(name) => {
      let gt = ts.get(&name).unwrap().global_type();
      return (Expr::RefLoc(SymLoc(name, gt, 0)), vec![], vec![], sn);
    }
    LValue::Index(ll, index) => {
      let (ex, mut stmt, mut p, mut n) = simplify_lvalue_ref(*ll, ts, sn);
      let sindex;
      let mut suffix = Vec::new();
      if let Some(idx) = simplify_simple_index(index.clone(), ts) {
        sindex = idx;
      } else {
        let isym = Symbol(n);
        let iloc = SymLoc(isym, GlobalType::Word(0), 0);
        let (mut index_stmt, n0) = simplify_expr_with_loc(iloc, index, ts, n+1);
        stmt.push(Statement::LetTemp(isym, Type::Reg(GlobalType::Word(0))));
        stmt.append(&mut index_stmt);
        sindex = SimpleIndex::Loc(iloc);
        p.push(isym);
        n = n0;
      }

      match ex {
        Expr::RefLoc(symloc) => {
          stmt.append(&mut suffix);
          return (Expr::RefLocIndex(symloc, sindex), stmt, p, n)
        }
        other => {
          let t = find_expr_type(&other, &ts.ts);
          let rsym = Symbol(n);
          let rloc = SymLoc(rsym, t, 0);
          stmt.push(Statement::LetTemp(rsym, Type::Reg(t)));
          stmt.push(Statement::AssignmentLoc(rloc, other));
          stmt.append(&mut suffix);
          p.push(rsym);
          return (Expr::RefLocIndex(rloc, sindex), stmt, p, n+1);
        }
      }
    }
    LValue::Dot(ll, field) => {
      let (ex, mut stmt, mut q, n) = simplify_lvalue_ref(*ll, ts, sn);
      match ex {
        Expr::RefLoc(SymLoc(p,t,offset)) => {
          let fd = t.getfield(field, &ts.st);
          if t.ptr_depth() == 1 {
            return (Expr::RefRefField(SymLoc(p,t,offset), fd.offset, fd.gtype), stmt, q, n);
          } else {
            return (Expr::RefLoc(SymLoc(p,fd.gtype,fd.offset+offset)), stmt, q, n);
          }
        }
        other => {
          let t = find_expr_type(&other, &ts.ts).deref();
          let fd = t.getfield(field, &ts.st);
          let sym = Symbol(n);
          let rloc = SymLoc(sym, t, 0);
          stmt.push(Statement::LetTemp(sym, Type::Reg(t)));
          stmt.push(Statement::AssignmentLoc(rloc, other));
          q.push(sym);
          if t.ptr_depth() == 1 {
            return (Expr::RefRefField(rloc, fd.offset, fd.gtype), stmt, q, n+1);
          } else {
            return (Expr::RefLoc(SymLoc(sym,fd.gtype,fd.offset)), stmt, q, n+1);
          }
        }
      }
    }
  }
}

fn simplify_simple_lvalue(lvalue: LValue, ts: &mut Types) -> Option<(SymLoc, Option<SimpleIndex>)> {
  match lvalue {
    lv @ LValue::Sym(name) => {
      if let Some(ty) = ts.get(&name) {
        let gt = ty.global_type();
        return Some((SymLoc(name, gt, 0), None)); 
      } else {
        return Some((SymLoc(name, GlobalType::Word(0), 0), None)); 
      }
    }
    LValue::Index(ll, index) => {
      if let Some((symloc, Option::None)) = simplify_simple_lvalue(*ll, ts) {
        if let Some(sindex) = simplify_simple_index(index, ts) {
          return Some((symloc, Some(sindex)));
        } else {
          return None;
        }
      } else {
        return None;
      }
    }
    LValue::Dot(ll, field) => {
      if let Some((SymLoc(name, t, offset), Option::None)) = simplify_simple_lvalue(*ll, ts) {
        match t {
          GlobalType::Struct(stname,0) => {
            let sdef = ts.st.get(&stname).unwrap();
            let fdef = sdef.fields.get(&field).unwrap();
            return Some((SymLoc(name, fdef.gtype, offset+fdef.offset), None));
          }
          GlobalType::Struct(stname,1) => {
            return None;
          }
          _ => panic!("type has no fields")
        }
      } else {
        return None;
      }
    }
  }
}



