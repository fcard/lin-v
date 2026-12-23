use crate::ast::*;
use std::collections::{HashMap,HashSet};

type ByName = HashMap<Symbol, ConstValue>;
type Types = HashMap<Symbol, GlobalType>;

pub fn eval_consts(top: &mut Top) {
  let mut by_name = ByName::new();
  let mut types = Types::new();

  for c in &top.consts {
    by_name.insert(c.name, c.value.clone());
    types.insert(c.name, c.ctype);
  }

  let mut consts = Vec::new();
  for name in by_name.clone().keys().cloned() {
    eval_const_from_name(name, &mut by_name);
    consts.push(ConstDef {
      name,
      ctype: types.get(&name).cloned().unwrap(), 
      value: by_name.get(&name).cloned().unwrap(),
    });
  }
  top.consts = consts;
}

fn eval_const_from_name(name: Symbol, b: &mut ByName) {
  let value = b.remove(&name).unwrap();
  if let ConstValue::Unevaluated(expr) = value {
    let evald = eval_const_from_expr(expr, b);
    b.insert(name, evald);
  } else {
    b.insert(name, value);
  }
}

fn eval_const_from_expr(e: Expr, b: &mut ByName) -> ConstValue {
  match e {
    Expr::Loc(SymLoc(name,_,_)) => {
      if !b.contains_key(&name) {
        panic!("undefined name or cycle found in constant");
      }
      eval_const_from_name(name, b);
      return b.get(&name).cloned().unwrap();
    }

    Expr::Word(w) => {
      match w {
        Word::Unsigned(n) => {
          return ConstValue::Word(n as i32);
        }
        Word::Signed(n) => {
          return ConstValue::Word(n);
        }
      }
    }

    Expr::Byte(b) => {
      match b {
        Byte::Unsigned(n) => {
          return ConstValue::Byte(n as i8);
        }
        Byte::Signed(n) => {
          return ConstValue::Byte(n);
        }
      }
    }

    Expr::Binary(x,op,y) => {
      let ex = eval_const_from_expr(*x, b);
      let ey = eval_const_from_expr(*y, b);
      macro_rules! num_op {
        ($op: tt) => {
          match (ex,ey) {
            (ConstValue::Word(wx), ConstValue::Word(wy)) => {
              return ConstValue::Word(wx $op wy);
            }
            (ConstValue::Byte(bx), ConstValue::Byte(by)) => {
              return ConstValue::Byte(bx $op by);
            }
            (ConstValue::Word(wx), ConstValue::Byte(by)) => {
              return ConstValue::Word(wx $op (by as i32));
            }
            (ConstValue::Byte(bx), ConstValue::Word(wy)) => {
              return ConstValue::Word((bx as i32) $op wy);
            }
            _ => panic!("invalid operands for add")
          }
        }
      }
      match op {
        BinaryOperator::Add => { num_op!(+) }
        BinaryOperator::Sub => { num_op!(-) }
        BinaryOperator::Mul => { num_op!(*) }
        BinaryOperator::Div => { num_op!(/) }
        BinaryOperator::Rem => { num_op!(%) }
        BinaryOperator::LSh => { num_op!(<<) }
        BinaryOperator::RSh => { num_op!(>>) }
        BinaryOperator::Or  => { num_op!(|) }
        BinaryOperator::And => { num_op!(&) }
        _ => todo!()
      }
    }

    Expr::Unary(op,x) => {
      let ex = eval_const_from_expr(*x, b);
      match (op, ex) {
        (UnaryOperator::Neg, ConstValue::Word(n)) => {
          return ConstValue::Word(-n);
        }
        (UnaryOperator::Neg, ConstValue::Byte(n)) => {
          return ConstValue::Byte(-n);
        }
        _ => todo!()
      }
    }

    _ => todo!()
  }
}
