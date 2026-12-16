use crate::ast::*;

pub fn simplify(mut ast: Top, mut sn: usize) -> (Top, usize) {
  let mut new_text = Vec::new();
  for function in ast.text {
    let (nfunc, n) = simplify_function(function,sn);
    new_text.push(nfunc);
    sn = n;
  }
  ast.text = new_text;
  return (ast, sn);
}

fn simplify_function(mut ast: Function, mut sn: usize) -> (Function, usize) {
  (ast.body, sn) = simplify_body(ast.body, sn);
  return (ast, sn);
}

fn simplify_body(ast: Vec<Statement>, mut sn: usize) -> (Vec<Statement>, usize) {
  let mut result = Vec::new();
  for stmt in ast {
    let (mut p,n) = simplify_statement(stmt, sn);
    result.append(&mut p);
    sn = n;
  }
  return (result, sn);
}

fn simplify_statement(ast: Statement, mut sn: usize) -> (Vec<Statement>, usize) {
  match ast {
    Statement::If(BooleanExpr::Chain(lhs, BooleanChainOperator::And, rhs), body) => {
      return simplify_statement(Statement::If(*lhs, vec![Statement::If(*rhs, body)]), sn);
    }
    Statement::If(BooleanExpr::Chain(lhs, BooleanChainOperator::Or, rhs), mut body) => {
      let mut new_stmt = Vec::new();
      let start = Symbol(sn);
      let end = Symbol(sn+1);
      new_stmt.append(&mut vec![
        Statement::If(*lhs, vec![Statement::Goto(start)]),
        Statement::If(*rhs, vec![Statement::Goto(start)]),
        Statement::Goto(end),
        Statement::Label(start)
      ]);
      new_stmt.append(&mut body);
      new_stmt.push(Statement::Label(end));
      return simplify_body(new_stmt, sn+2);
    }
    Statement::If(condition, body) => {
      let (cond, mut cond_stmt, n) = simplify_boolean_expr(condition, sn);
      let mut unlets = Vec::new();
      for i in sn..n {
        unlets.push(Statement::Unlet(Symbol(i)));
      }
      let mut new_stmt = unlets.clone();
      let (mut stmt, n) = simplify_body(body, n);
      new_stmt.append(&mut stmt);
      cond_stmt.push(Statement::If(cond, new_stmt));
      cond_stmt.append(&mut unlets);
      return (cond_stmt, n);
    }
    Statement::While(condition, mut body) => {
      let mut new_stmt = Vec::new();
      let start = Symbol(sn);
      let end = Symbol(sn+1);
      let (cond, mut cond_stmt, n) = simplify_boolean_expr(condition, sn+2);
      new_stmt.append(&mut cond_stmt);
      new_stmt.push(Statement::If(BooleanExpr::Not(Box::new(cond.clone())), vec![Statement::Goto(end)]));
      new_stmt.push(Statement::Label(start));
      new_stmt.append(&mut body);
      new_stmt.push(Statement::If(cond, vec![Statement::Goto(start)]));
      new_stmt.push(Statement::Label(end));
      return simplify_body(new_stmt, n);
    }
    Statement::ForInt(name, from, to, mut body) => {
      let mut new_stmt = Vec::new();
      let to_reg = Symbol(sn);
      let start = Symbol(sn+1);
      let end = Symbol(sn+2);
      let (mut from_stmt, n) = simplify_expr_with_reg(name, from, sn+3);
      let (mut to_stmt, n) = simplify_expr_with_reg(to_reg, to, n);
      body.push(Statement::Assignment(name,
        AssignmentOperator::Eq,
        Expr::Binary(Box::new(Expr::Ident(name)),
                     BinaryOperator::Add,
                     Box::new(Expr::Word(Word::Signed(1))))));
      new_stmt.push(Statement::LetTemp(name));
      new_stmt.push(Statement::LetTemp(to_reg));
      new_stmt.append(&mut from_stmt);
      new_stmt.append(&mut to_stmt);
      new_stmt.push(Statement::Label(start));
      new_stmt.push(Statement::While(
        BooleanExpr::Comparison(Box::new(Expr::Ident(name)),
                                ComparisonOperator::LEq,
                                Box::new(Expr::Ident(to_reg))), body));
      new_stmt.push(Statement::Label(end));
      new_stmt.push(Statement::Unlet(name));
      new_stmt.push(Statement::Unlet(to_reg));
      return simplify_body(new_stmt, n);
    }
    Statement::Let(name, value) => {
      let (expr, expr_stmt, n) = simplify_expr_let(name, value, sn);
      return (expr_stmt, n);
    }
    Statement::LetBlock(name, value, body) => {
      let (expr, expr_stmt, n) = simplify_expr_let_block(name, value, body, sn);
      return (expr_stmt, n);
    }
    Statement::Assignment(name, AssignmentOperator::Eq, value) => {
      let (expr_stmt, n) = simplify_expr_with_reg(name, value, sn);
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
      return simplify_body(vec![Statement::Assignment(name, AssignmentOperator::Eq, v)], sn);
    }
    Statement::Return(values) => {
      let mut expr_stmt = Vec::new();
      let mut exprs = Vec::new();
      for value in values {
        let (expr, mut stmt, n) = simplify_expr(value, sn);
        exprs.push(expr);
        expr_stmt.append(&mut stmt);
        sn = n;
      }
      expr_stmt.push(Statement::Return(exprs));
      return (expr_stmt, sn);
    }
    Statement::Call(name, args) => {
      let mut new_stmt = Vec::new();
      let mut new_expr = Vec::new();
      let pn = sn;
      for arg in args {
        let (expr, mut expr_stmt, n) = simplify_expr(arg, sn);
        new_stmt.append(&mut expr_stmt);
        new_expr.push(expr);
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
        let (expr, mut expr_stmt, n) = simplify_expr(arg, sn);
        new_stmt.append(&mut expr_stmt);
        new_expr.push(expr);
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

fn simplify_boolean_expr(ast: BooleanExpr, sn: usize) -> (BooleanExpr, Vec<Statement>, usize) {
  match ast {
    BooleanExpr::Comparison(lhs, op, rhs) => {
      let (blhs, mut blhs_stmt, n) = simplify_expr(*lhs, sn);
      let (brhs, mut brhs_stmt, n) = simplify_expr(*rhs, n);
      blhs_stmt.append(&mut brhs_stmt);
      return (BooleanExpr::Comparison(Box::new(blhs), op, Box::new(brhs)), blhs_stmt, n);
    }

    BooleanExpr::Chain(lhs, op, rhs) => {
      let (blhs, mut blhs_stmt, n) = simplify_boolean_expr(*lhs, sn);
      let (brhs, mut brhs_stmt, n) = simplify_boolean_expr(*rhs, n);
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
        BooleanExpr::Comparison(lhs, ComparisonOperator::Eq, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::NEq, rhs)
        }
        BooleanExpr::Comparison(lhs, ComparisonOperator::NEq, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::Eq, rhs)
        }
        BooleanExpr::Comparison(lhs, ComparisonOperator::Lt, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::GEq, rhs)
        }
        BooleanExpr::Comparison(lhs, ComparisonOperator::LEq, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::Gt, rhs)
        }
        BooleanExpr::Comparison(lhs, ComparisonOperator::Gt, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::LEq, rhs)
        }
        BooleanExpr::Comparison(lhs, ComparisonOperator::GEq, rhs) => {
          BooleanExpr::Comparison(lhs, ComparisonOperator::Lt, rhs)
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
      return simplify_boolean_expr(new_condition, sn);
    }
    a => {
      return (a, vec![], sn);
    }
  }
}

fn simplify_expr(ast: Expr, sn: usize) -> (Expr, Vec<Statement>, usize) {
  if let Expr::Ident(p) = ast {
    return (Expr::Ident(p), vec![], sn);
  } else {
    let p = Symbol(sn);
    let mut k0 = Vec::new();
    let (mut k, n) = simplify_expr_with_reg(p, ast, sn+1);
    k0.push(Statement::LetTemp(p));
    k0.append(&mut k);
    return (Expr::Ident(p), k0, n);
  }
}

fn simplify_expr_with_reg(name: Symbol, ast: Expr, sn: usize) -> (Vec<Statement>, usize) {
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
                let i = TypedSymbol(Type::RegWord, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, sn+1);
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
                let i = TypedSymbol(Type::RegWord, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, sn+1);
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
                let i = TypedSymbol(Type::RegWord, p);
                let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, sn+1);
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
              let i = TypedSymbol(Type::RegWord, p);
              let (_,x,y) = simplify_expr_let_block(i, Expr::Word(rn), b, sn+1);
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
            let i = TypedSymbol(Type::RegWord, p);
            let (_,x,y) = simplify_expr_let_block(i, Expr::Word(ln), b, sn+1);
            return (x,y);
          }
        }

        (Expr::Ident(ln), r) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Ident(ln)), op, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(Type::RegWord, p);
          let (_,x,y) = simplify_expr_let_block(i, r, b, sn+1);
          return (x,y);
        }

        (l, Expr::Ident(rn)) => {
          let p = Symbol(sn);
          let a = Expr::Binary(Box::new(Expr::Ident(p)), op, Box::new(Expr::Ident(rn)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(Type::RegWord, p);
          let (_,x,y) = simplify_expr_let_block(i, l, b, sn+1);
          return (x,y);
        }

        (l,r) => {
          let p0 = Symbol(sn);
          let p1 = Symbol(sn+1);
          let a = Expr::Binary(Box::new(Expr::Ident(p0)), op, Box::new(Expr::Ident(p1)));
          let i0 = TypedSymbol(Type::RegWord, p0);
          let i1 = TypedSymbol(Type::RegWord, p1);
          let b0 = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let b1 = vec![Statement::LetBlock(i0, l, b0)];
          let (_,x,y) = simplify_expr_let_block(i1, r, b1, sn+2);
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
            let i = TypedSymbol(Type::RegWord, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, sn+1);
            return (x,y);
          }
        }
        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::Neg, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(Type::RegWord, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, sn+1);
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
            let i = TypedSymbol(Type::RegWord, p);
            let (_,x,y) = simplify_expr_let_block(i, rhs, b, sn+1);
            return (x,y);
          }
        }
        rhs => {
          let p = Symbol(sn);
          let a = Expr::Unary(UnaryOperator::BNot, Box::new(Expr::Ident(p)));
          let b = vec![Statement::Assignment(name, AssignmentOperator::Eq, a)];
          let i = TypedSymbol(Type::RegWord, p);
          let (_,x,y) = simplify_expr_let_block(i, rhs, b, sn+1);
          return (x,y);
        }
      }
    }
    Expr::Call(fname, args) => {
      let (mut stmt, n) = simplify_body(vec![Statement::Call(fname, args)], sn);
      stmt.push(Statement::Assignment(name, AssignmentOperator::Eq, Expr::Ret(0)));
      return (stmt, n);
    }
    a => {
      return (vec![Statement::Assignment(name, AssignmentOperator::Eq, a)], sn);
    }
  }
}

fn simplify_expr_let_block(name: TypedSymbol, ast: Expr, body: Vec<Statement>, sn: usize) -> (Expr, Vec<Statement>, usize) {
  let mut k0 = Vec::new();
  let (mut m, n) = simplify_expr_with_reg(name.1, ast, sn);
  let (mut k, n) = simplify_body(body, n);
  k0.push(Statement::LetTemp(name.1));
  k0.append(&mut m);
  k0.append(&mut k);
  k0.push(Statement::Unlet(name.1));
  return (Expr::Ident(name.1), k0, n);
}

fn simplify_expr_let(name: TypedSymbol, ast: Expr, sn: usize) -> (Expr, Vec<Statement>, usize) {
  let mut k0 = Vec::new();
  let (mut k, n) = simplify_expr_with_reg(name.1, ast, sn);
  k0.push(Statement::LetTemp(name.1));
  k0.append(&mut k);
  return (Expr::Ident(name.1), k0, n);
}



