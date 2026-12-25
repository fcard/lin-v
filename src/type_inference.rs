use crate::ast::*;
use crate::return_type::*;
use std::fmt::Debug;
use std::collections::{HashMap, HashSet};

pub fn infer_types(mut top: Top) -> Top {
  let mut types = Types::new(top.structs.clone());
  for global in &top.data {
    types.insert(global.name, global.gtype);
  }

  for global in &top.consts {
    types.insert(global.name, global.ctype);
  }

  for function in &top.text {
    types.insert(function.name, GlobalType::Function(function.name,1));
  }

  let mut newtext = Vec::new();
  for function in top.text {
    newtext.push(infer_types_in_function(function, &mut types));
  }
  top.text = newtext;
  return top;
}

pub fn infer_types_in_function(mut function: Function, ts: &mut Types) -> Function {
  ts.push();
  for TypedSymbol(t,n) in &function.args {
    ts.insert(*n, t.global_type());
  }
  function.body = infer_types_in_body(function.body, ts);
  ts.pop();
  return function;
}

fn infer_types_in_body(body: Vec<Statement>, ts: &mut Types) -> Vec<Statement> {
  let mut result = Vec::new();
  for stmt in body {
    match stmt {
      Statement::If(cond, then, elsc) => {
        ts.push();
        let b0 = infer_types_in_body(then, ts);
        ts.pop();

        ts.push();
        let b1 = infer_types_in_body(elsc, ts);
        ts.pop();

        result.push(Statement::If(cond, b0, b1));
      }
      Statement::While(cond, body) => {
        ts.push();
        let b0 = infer_types_in_body(body, ts);
        ts.pop();

        result.push(Statement::While(cond, b0));
      }
      Statement::ForInt(name,from,to,body) => {
        ts.push();
        ts.insert(name, GlobalType::Word(0));
        let b0 = infer_types_in_body(body, ts);
        ts.pop();

        result.push(Statement::ForInt(name, from, to, b0));
      }

      Statement::Let(TypedSymbol(t,n), expr) => {
        let t0;
        if t.global_type() == GlobalType::Unknown {
          t0 = find_expr_type(&expr,ts);
        } else {
          t0 = t.global_type();
        }
        ts.insert(n, t0);

        result.push(Statement::Let(TypedSymbol(t.subs(t0), n), expr));
      }

      Statement::LetBlock(TypedSymbol(t,n), expr, body) => {
        ts.push();
        let t0;
        if t.global_type() == GlobalType::Unknown {
          t0 = find_expr_type(&expr,ts);
        } else {
          t0 = t.global_type();
        }
        ts.insert(n, t0);

        let b0 = infer_types_in_body(body, ts);
        ts.pop();

        result.push(Statement::LetBlock(TypedSymbol(t.subs(t0), n), expr, b0));
      }

      Statement::LetArray(TypedSymbol(t,n), expr, size) => {
        let t0;
        if t.global_type() == GlobalType::Unknown {
          t0 = find_expr_type(&expr,ts).deref();
        } else {
          t0 = t.global_type();
        }
        ts.insert(n, t0.sref());

        result.push(Statement::LetArray(TypedSymbol(t.subs(t0), n), expr, size));
      }

      Statement::LetBlockArray(TypedSymbol(t,n), expr, size, body) => {
        ts.push();
        let t0;
        if t.global_type() == GlobalType::Unknown {
          t0 = find_expr_type(&expr,ts).deref();
        } else {
          t0 = t.global_type();
        }
        ts.insert(n, t0.sref());

        let b0 = infer_types_in_body(body, ts);
        ts.pop();

        result.push(Statement::LetBlockArray(TypedSymbol(t.subs(t0), n), expr, size, b0));
      }
      a => { result.push(a) }
    }
  }
  return result;
}

