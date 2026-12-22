use crate::ast::*;
use std::collections::HashMap;

type Types = HashMap<Symbol, Type>;

const TRW: Type = Type::Reg(GlobalType::Word(0));

pub fn simplify(mut ast: Top, mut sn: usize) -> (Top, usize) {
  let mut new_text = Vec::new();
  let mut types = Types::new();
  for global in &ast.data {
    types.insert(global.name, Type::Global(global.gtype));
  }
  for c in &ast.consts {
    types.insert(c.name, Type::Const(c.ctype));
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
        stmt.append(&mut elsc);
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
      ]);
      new_stmt.append(&mut elsc);
      new_stmt.append(&mut vec![
        Statement::Goto(end),
        Statement::Label(start)
      ]);
      new_stmt.append(&mut body);
      new_stmt.push(Statement::Label(end));
      return simplify_body(new_stmt, ts, sn+2);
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
          ]);
          new_stmt.append(&mut elsc);
          new_stmt.append(&mut vec![
            Statement::Goto(end),
            Statement::Label(start)
          ]);
          new_stmt.append(&mut body);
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
            stmt.append(&mut elsc);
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
      let (mut stmt, n) = simplify_body(body, ts, n);
      let (mut etmt, n) = simplify_body(elsc, ts, n);
      new_stmt.append(&mut stmt);
      new_etmt.append(&mut etmt);
      cond_stmt.push(Statement::If(cond, new_stmt, new_etmt));
      cond_stmt.append(&mut unlets);
      return (cond_stmt, n);
    }

    Statement::While(condition, mut body) => {
      let mut new_stmt = Vec::new();
      let start = Symbol(sn);
      let end = Symbol(sn+1);
      let (cond, mut cond_stmt, n) = simplify_boolean_expr(condition, ts, sn+2);
      let mut unlets = Vec::new();
      for i in (sn+2)..n {
        unlets.push(Statement::Unlet(Symbol(i)));
      }
      new_stmt.append(&mut cond_stmt);
      new_stmt.push(Statement::If(BooleanExpr::Not(Box::new(cond.clone())), vec![Statement::Goto(end)], vec![]));
      new_stmt.push(Statement::Label(start));
      new_stmt.append(&mut body);
      new_stmt.push(Statement::If(cond, vec![Statement::Goto(start)], vec![]));
      new_stmt.push(Statement::Label(end));
      new_stmt.append(&mut unlets);
      return simplify_body(new_stmt, ts, n);
    }
    Statement::ForInt(name, from, to, mut body) => {
      let mut new_stmt = Vec::new();
      let to_reg = Symbol(sn);
      let start = Symbol(sn+1);
      let end = Symbol(sn+2);
      let (mut from_stmt, n) = simplify_expr_with_reg(name, from, ts, sn+3);
      let (mut to_stmt, n) = simplify_expr_with_reg(to_reg, to, ts, n);
      body.push(Statement::Assignment(name,
        AssignmentOperator::Eq,
        Expr::Binary(Box::new(Expr::Ident(name)),
                     BinaryOperator::Add,
                     Box::new(Expr::Word(Word::Signed(1))))));
      new_stmt.push(Statement::LetTemp(name, TRW));
      new_stmt.push(Statement::LetTemp(to_reg, TRW));
      new_stmt.append(&mut from_stmt);
      new_stmt.append(&mut to_stmt);
      new_stmt.push(Statement::Label(start));
      new_stmt.push(Statement::While(
        BooleanExpr::ComparisonSym(name, ComparisonOperator::LEq, to_reg), body));
      new_stmt.push(Statement::Label(end));
      new_stmt.push(Statement::Unlet(name));
      new_stmt.push(Statement::Unlet(to_reg));
      return simplify_body(new_stmt, ts, n);
    }
    Statement::Let(name, value) => {
      let (_, expr_stmt, n) = simplify_expr_let(name, value, ts, sn);
      return (expr_stmt, n);
    }
    Statement::LetArray(name, value, size) => {
      match value {
        Expr::Array(array) => {
          let mut stmt = vec![Statement::LetTempArray(name.1, name.0, size)];
          let array_tmp = Symbol(sn);
          let array_tmp_e = Expr::Ident(array_tmp);
          stmt.push(Statement::LetTemp(array_tmp, TRW));
          stmt.push(Statement::Assignment(array_tmp, AssignmentOperator::Eq, array_tmp_e));
          let mut i = 0;
          let mi = if name.0.global_type().is_byte_type() {4096} else {1024};
          let ei = Expr::Word(Word::Unsigned(4096));
          for elt in array {
            if i >= mi {
              i = 0;
              stmt.push(Statement::Assignment(array_tmp, AssignmentOperator::Add, ei.clone()));
            }
            stmt.push(Statement::ArrayToArraySubAssignment(array_tmp, i, elt));
            i += 1;
          }
          stmt.push(Statement::Unlet(array_tmp));
          return simplify_body(stmt, ts, sn+1);
        }
        _ => todo!()
      }
    }

    Statement::LetBlock(name, value, body) => {
      let (_, expr_stmt, n) = simplify_expr_let_block(name, value, body, ts, sn);
      return (expr_stmt, n);
    }

    Statement::ArrayToArraySubAssignment(array, i, value) => {
      let (name, mut expr_stmt, n) = simplify_expr(value, ts, sn);
      expr_stmt.push(Statement::ArrayToArraySubAssignmentSym(array, i, name));
      expr_stmt.push(Statement::Unlet(name));
      return (expr_stmt, n);
    }

    Statement::DerefArrayAssignment(name, index, op, value) => {
      let p = Symbol(sn);
      let a = Expr::Index(Box::new(Expr::Ident(name)), Box::new(index));
      return simplify_body(vec![
        Statement::LetTemp(p, TRW),
        Statement::Assignment(name, AssignmentOperator::Eq, a),
        Statement::ArrayAssignment(p, Expr::Word(Word::Unsigned(0)), AssignmentOperator::Eq, value),
        Statement::Unlet(p),
      ],
      ts, sn+1);
    }

    Statement::ArrayAssignment(name, Expr::Ident(index), AssignmentOperator::Eq, Expr::Ident(vx)) => {
      return (vec![Statement::ArrayAssignmentSym(name, index, vx)], sn);
    }

    Statement::ArrayAssignment(name, Expr::Word(w), AssignmentOperator::Eq, Expr::Ident(vx)) => {
      return (vec![Statement::ArrayAssignmentWord(name, w, vx)], sn);
    }

    Statement::ArrayAssignment(name, Expr::Ident(index), AssignmentOperator::Eq, value) => {
      let vx = Symbol(sn);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+1);
      expr_stmt.push(Statement::ArrayAssignmentSym(name, index, vx));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      return (expr_stmt, n);
    }

    Statement::ArrayAssignment(name, Expr::Word(w), AssignmentOperator::Eq, value) => {
      let vx = Symbol(sn);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+1);
      expr_stmt.push(Statement::ArrayAssignmentWord(name, w, vx));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      return (expr_stmt, n);
    }

    Statement::ArrayAssignment(name, index, AssignmentOperator::Eq, value) => {
      let vx = Symbol(sn);
      let ix = Symbol(sn+1);
      let (mut expr_stmt, n) = simplify_expr_with_reg(vx, value, ts, sn+2);
      let (mut indx_stmt, n) = simplify_expr_with_reg(ix, index, ts, n);
      expr_stmt.append(&mut indx_stmt);
      expr_stmt.push(Statement::ArrayAssignmentSym(name, ix, vx));
      expr_stmt.insert(0, Statement::LetTemp(vx, TRW));
      expr_stmt.insert(0, Statement::LetTemp(ix, TRW));
      expr_stmt.push(Statement::Unlet(vx));
      expr_stmt.push(Statement::Unlet(ix));
      return (expr_stmt, n);
    }

    Statement::Assignment(name, AssignmentOperator::Eq, value) => {
      let (expr_stmt, n) = simplify_expr_with_reg(name, value, ts, sn);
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
      let v = Expr::Binary(Box::new(Expr::Ident(name)), binop, Box::new(value));
      return simplify_body(vec![Statement::Assignment(name, AssignmentOperator::Eq, v)], ts, sn);
    }
    Statement::Return(values) => {
      let mut expr_stmt = Vec::new();
      let mut exprs = Vec::new();
      let mut unlets = Vec::new();
      for value in values {
        let sym = Symbol(sn);
        let (mut stmt, n) = simplify_expr_with_reg(sym, value, ts, sn+1);
        expr_stmt.push(Statement::LetTemp(sym, TRW));
        exprs.push(Expr::Ident(sym));
        unlets.push(Statement::Unlet(sym));
        expr_stmt.append(&mut stmt);
        sn = n;
      }
      expr_stmt.push(Statement::Return(exprs));
      expr_stmt.append(&mut unlets);
      return (expr_stmt, sn);
    }
    Statement::Call(name, args) => {
      let mut new_stmt = Vec::new();
      let mut new_expr = Vec::new();
      let pn = sn;
      for arg in args {
        let (expr, mut expr_stmt, n) = simplify_expr(arg, ts, sn);
        new_stmt.append(&mut expr_stmt);
        new_expr.push(Expr::Ident(expr));
        sn = n;
      }
      new_stmt.push(Statement::Call(name, new_expr));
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
        new_expr.push(Expr::Ident(expr));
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
    BooleanExpr::Ident(name) => {
      if let Some(Type::Stack(_)|Type::Global(_)) = ts.get(&name) {
        let mut p = Symbol(sn);
        let mut stmt = vec![Statement::LetTemp(p, TRW)];
        return (BooleanExpr::Ident(p), stmt, sn+1);
      } else {
        return (BooleanExpr::Ident(name), vec![], sn);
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
        a @ BooleanExpr::Ident(name) => {
          return (a, vec![], sn);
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

fn simplify_expr(ast: Expr, ts: &mut Types, sn: usize) -> (Symbol, Vec<Statement>, usize) {
if let Expr::Ident(p) = ast {
return (p, vec![], sn);
} else {
let p = Symbol(sn);
let mut k0 = Vec::new();
let (mut k, n) = simplify_expr_with_reg(p, ast, ts, sn+1);
k0.push(Statement::LetTemp(p, TRW));
k0.append(&mut k);
return (p, k0, n);
}
}

fn simplify_expr_with_reg(name: Symbol, ast: Expr, ts: &mut Types, sn: usize) -> (Vec<Statement>, usize) {
  match ast {
    Expr::Binary(lhs, op, rhs) => {
      match (*lhs, *rhs) {
        (Expr::Word(ln), Expr::Word(rn)) => {
          let a = Expr::Binary(Box::new(Expr::Word(ln)), op, Box::new(Expr::Word(rn)));
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }

        (Expr::Ident(ln), Expr::Ident(rn)) => {
          let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(rn)));
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }

        (Expr::Ident(ln), Expr::Word(rn)) => {
          match op {
            BinaryOperator::Add => {
              let cmp = match rn {
                Word::Signed(n) => n > 2047 || n < -2048,
                Word::Unsigned(n) => n > 4096
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
                let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Word(rn)));
                return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
              }
            }
            BinaryOperator::Sub => {
              let (cmp, w) = match rn {
                Word::Signed(n) => (n > 2048 || n < -2047, Word::Signed(-n)),
                Word::Unsigned(n) => (n > 2048, Word::Signed(-(i32::try_from(n).unwrap())))
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
                let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), BinaryOperator::Add, Box::new(Expr::Word(w)));
                return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
              }
            }
            BinaryOperator::LSh | BinaryOperator::RSh => {
              let cmp = match rn {
                Word::Signed(n) => n > 31 || n < 0,
                Word::Unsigned(n) => n > 31
              };
              if cmp {
                let p = Symbol(sn);
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
                let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
                let i = TypedSymbol(TRW, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
                return (x,y);
              } else {
                let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Word(rn)));
                return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
              }
            }
            _ => {
              let p = Symbol(sn);
              let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
              let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
              let i = TypedSymbol(TRW, p);
              let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, ts, sn+1);
              return (x,y);
            }
          }
        }
        
        (Expr::Word(ln), Expr::Ident(rn)) => {
          if op == BinaryOperator::Add {
            let a = Expr::Binary(Box::new(Expr::Ident(rn)), op, Box::new(Expr::Word(ln)));
            return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Binary(Box::new(Expr::Ident(p)), op, Box::new(Expr::Ident(rn)));
            let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, Expr::Word(ln), b, ts, sn+1);
            return (x,y);
          }
        }

        (Expr::Ident(ln), r) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, r, b, ts, sn+1);
          return (x,y);
        }

        (l, Expr::Ident(rn)) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Ident(p)), op, Box::new(Expr::Ident(rn)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, l, b, ts, sn+1);
          return (x,y);
        }

        (l,r) => {
          let p0 = Symbol(sn);
          let p1 = Symbol(sn+1);
          let a = Expr::Binary(Box::new(Expr::Ident(p0)), op, Box::new(Expr::Ident(p1)));
          let i0 = TypedSymbol(TRW, p0);
          let i1 = TypedSymbol(TRW, p1);
          let b0 = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let b1 = vec![Statement::LetBlock(i0, l, b0)];
          let (_,x,y) = simplify_expr_let_block(i1, r, b1, ts, sn+2);
          return (x,y);
        }
      }
    }
    Expr::Unary(UnaryOperator::Neg, rhs) => {
      match *rhs {
        rhs @ Expr::Ident(_) => {
          let a = Expr::Unary(UnaryOperator::Neg, Box::new(rhs));
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }

        rhs @ Expr::Word(Word::Signed(n)) => {
          if n < 2048 && n > -2047 {
            let a = Expr::Unary(UnaryOperator::Neg, Box::new(rhs));
            return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Unary(UnaryOperator::Neg, Box::new(Expr::Ident(p)));
            let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
            return (x,y);
          }
        }
        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::Neg, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
          return (x,y);
        }
      }
    }
    Expr::Unary(UnaryOperator::BNot, rhs) => {
      match *rhs {
        rhs @ Expr::Ident(_) => {
          let a = Expr::Unary(UnaryOperator::BNot, Box::new(rhs));
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }

        rhs @ Expr::Word(Word::Signed(n)) => {
          if (!n) <= 2047 && (!n) >= -2048 {
            let a = Expr::Word(Word::Signed(!n));
            return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
          } else {
            let p = Symbol(sn);
            let a = Expr::Unary(UnaryOperator::BNot, Box::new(Expr::Ident(p)));
            let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
            let i = TypedSymbol(TRW, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
            return (x,y);
          }
        }
        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::BNot, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(TRW, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, ts, sn+1);
          return (x,y);
        }
      }
    }

    Expr::Malloc(size) => {
      let (mut stmt, n) = simplify_body(vec![Statement::System(SystemFunction::Malloc, vec![*size])], ts, sn);
      stmt.push(Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ret(0)));
      return (stmt, n);
    }

    Expr::Call(fname, args) => {
      let (mut stmt, n) = simplify_body(vec![Statement::Call(fname, args)], ts, sn);
      stmt.push(Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ret(0)));
      return (stmt, n);
    }

    Expr::Index(expr, index) => {
      match (*expr, *index) {
        (Expr::Ident(p), Expr::Ident(q)) => {
          let a = Expr::IndexSym(p, q);
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }
        (Expr::Ident(p), Expr::Word(w)) => {
          let a = Expr::IndexWord(p, w);
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }
        (Expr::Ident(p), qexpr) => {
          let q = Symbol(sn);
          let a = Expr::IndexSym(p, q);
          let i = TypedSymbol(TRW, q);
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let (_,x,y) = simplify_expr_let_block(i, qexpr, b, ts, sn+1);
          return (x,y);
        }
        (pexpr, qexpr) => {
          let p0 = Symbol(sn);
          let p1 = Symbol(sn+1);
          let a = Expr::IndexSym(p0, p1);
          let i0 = TypedSymbol(TRW, p0);
          let i1 = TypedSymbol(TRW, p1);
          let b0 = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let b1 = vec![Statement::LetBlock(i0, pexpr, b0)];
          let (_,x,y) = simplify_expr_let_block(i1, qexpr, b1, ts, sn+2);
          return (x,y);
        }
      }
    }

    Expr::Reference(p) => {
      let a = Expr::RefSym(p);
      return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
    }

    Expr::RefIndex(p, index) => {
      match *index {
        Expr::Ident(q) => {
          let a = Expr::RefIndexSym(p, q);
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }
        Expr::Word(w) => {
          let a = Expr::RefIndexWord(p, w);
          return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
        }
        qexpr => {
          let q = Symbol(sn);
          let a = Expr::RefIndexSym(p, q);
          let i = TypedSymbol(TRW, q);
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let (_,x,y) = simplify_expr_let_block(i, qexpr, b, ts, sn+1);
          return (x,y);
        }
      }
    }

    a => {
      return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
    }
  }
}

fn simplify_expr_let_block(name: TypedSymbol, ast: Expr, body: Vec<Statement>, ts: &mut Types, sn: usize)
  -> (Symbol, Vec<Statement>, usize) {
  let mut k0 = Vec::new();
  let (mut m, n) = simplify_expr_with_reg(name.1, ast, ts, sn);
  let (mut k, n) = simplify_body(body, ts, n);
  k0.push(Statement::LetTemp(name.1, name.0));
  k0.append(&mut m);
  k0.append(&mut k);
  k0.push(Statement::Unlet(name.1));
  ts.insert(name.1, name.0);
  return (name.1, k0, n);
}

fn simplify_expr_let(name: TypedSymbol, ast: Expr, ts: &mut Types, sn: usize) -> (Symbol, Vec<Statement>, usize) {
  let mut k0 = Vec::new();
  let (mut k, n) = simplify_expr_with_reg(name.1, ast, ts, sn);
  k0.push(Statement::LetTemp(name.1, name.0));
  k0.append(&mut k);
  ts.insert(name.1, name.0);
  return (name.1, k0, n);
}



