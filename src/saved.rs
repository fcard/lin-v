use crate::ast::*;
use std::collections::HashMap;

struct SavedInfo {
  saved: bool,
  depth: usize,
  param: bool,
  marked: bool,
}

struct SavedMap {
  map: HashMap<Symbol, Vec<SavedInfo>>,
  args: Vec<Symbol>,
  saved: HashMap<Symbol,bool>,
  stack_vals: HashMap<Symbol, usize>,
  stack_last: usize
}

pub fn find_saved(ast: &mut Top) {
  for function in &mut ast.text {
    let mut saved = SavedMap {
      map: HashMap::new(),
      args: Vec::new(),
      saved: HashMap::new(),
      stack_vals: HashMap::new(),
      stack_last: 0
    };
    find_saved_in_function(function, &mut saved);
    function.saved = saved.saved;
    function.stack = saved.stack_vals;
    function.stack_size = saved.stack_last;
  }
}

fn find_saved_in_function(ast: &Function, saved: &mut SavedMap) {
  for TypedSymbol(_,arg) in &ast.args {
    saved.map.insert(*arg, vec![SavedInfo { saved: false, depth: 0, param: true, marked: false }]);
    saved.args.push(*arg);
  }
  find_saved_in_body(&ast.body, saved, 0);
}

fn find_saved_in_body(ast: &Vec<Statement>, saved: &mut SavedMap, depth: usize) {
  for stmt in ast {
    match stmt {
      Statement::LetTempArray(p, Type::Stack(GlobalType::Word(_)), size) => {
        let n;
        let s = *size as usize;
        if saved.stack_last % 4 == 0 {
          n = saved.stack_last;
        } else {
          n = saved.stack_last + (4 - (saved.stack_last % 4));
        }
        saved.stack_vals.insert(*p, n);
        saved.stack_last = n + 4 + 4*s;
      }

      Statement::LetTempArray(p, Type::Stack(GlobalType::Byte(d)), size) => {
        let n;
        let s = *size as usize;
        if saved.stack_last % 4 == 0 {
          n = saved.stack_last;
        } else {
          n = saved.stack_last + (4 - (saved.stack_last % 4));
        }
        saved.stack_vals.insert(*p, n);
        if *d > 0 {
          saved.stack_last = n + 4 + 4*s;
        } else {
          saved.stack_last = n + 4 + s;
        }
      }

      Statement::LetTemp(p, Type::Stack(GlobalType::Word(_))) => {
        let n;
        if saved.stack_last % 4 == 0 {
          n = saved.stack_last;
        } else {
          n = saved.stack_last + (4 - (saved.stack_last % 4));
        }
        saved.stack_vals.insert(*p, n);
        saved.stack_last = n + 4;
      }

      Statement::LetTemp(p, Type::Stack(GlobalType::Byte(n))) => {
        if *n > 0 {
          let n;
          if saved.stack_last % 4 == 0 {
            n = saved.stack_last;
          } else {
            n = saved.stack_last + (4 - (saved.stack_last % 4));
          }
          saved.stack_vals.insert(*p, n);
          saved.stack_last = n + 4;
        } else {
          let n = saved.stack_last;
          saved.stack_vals.insert(*p, n);
          saved.stack_last = n + 1;
        }
      }

      Statement::LetTemp(p, Type::Reg(_)) => {
        let sip = SavedInfo { saved: false, depth, param: false, marked: false };
        if let Some(si) = saved.map.get_mut(&p) {
          si.push(sip);
        } else {
          saved.map.insert(*p, vec![sip]);
        }
      }
      Statement::Unlet(p) => {
        if let Some(si) = saved.map.get_mut(&p) {
          if let Some(dp) = si.last() {
            if dp.depth == depth {
              si.pop();
            }
          }
        }
      }
      Statement::If(cond, body, elsc) => {
        find_saved_in_boolean_expr(&cond, saved);
        find_saved_in_body(&body, saved, depth+1);
        find_saved_in_body(&elsc, saved, depth+1);
      }
      Statement::Call(name, params) => {
        for param in params {
          find_saved_in_param(param, saved);
        }
        for i in 0..params.len().min(saved.args.len()) {
          let arg = saved.args[i];
          if let Some(si) = saved.map.get_mut(&arg) {
            let mut sip = si.last_mut().unwrap();
            sip.marked = true;
          }
        }
        for si in saved.map.values_mut() {
          if let Some(mut sip) = si.last_mut() {
            if !sip.param {
              sip.marked = true;
            }
          }
        }
      }
      Statement::System(name, params) => {
        for param in params {
          find_saved_in_param(param, saved);
        }
        for i in 0..params.len().min(saved.args.len()) {
          let arg = saved.args[i];
          if let Some(si) = saved.map.get_mut(&arg) {
            let mut sip = si.last_mut().unwrap();
            sip.marked = true;
          }
        }
      }
      Statement::Assignment(name, op, value) => {
        if let Some(si) = saved.map.get_mut(&name) {
          let mut sip = si.last_mut().unwrap();
          sip.marked = false;
        }
        find_saved_in_expr(value, saved);
      }
      Statement::ArrayAssignmentSym(name, index, value) => {
        find_saved_in_expr(&Expr::Ident(*name), saved);
        find_saved_in_expr(&Expr::Ident(*index), saved);
        find_saved_in_expr(&Expr::Ident(*value), saved);
      }
      Statement::ArrayAssignmentWord(name, index, value) => {
        find_saved_in_expr(&Expr::Ident(*name), saved);
        find_saved_in_expr(&Expr::Ident(*value), saved);
      }
      Statement::Return(values) => {
        for value in values {
          find_saved_in_expr(value, saved);
        }
      }
      _ => {}
    }
  }
}

fn find_saved_in_boolean_expr(b: &BooleanExpr, saved: &mut SavedMap) {
  match b {
    BooleanExpr::Ident(p) => {
      find_saved_in_expr(&Expr::Ident(*p), saved);
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      find_saved_in_expr(&lhs, saved);
      find_saved_in_expr(&rhs, saved);
    }

    BooleanExpr::ComparisonSym(lhs, op, rhs) => {
      find_saved_in_expr(&Expr::Ident(*lhs), saved);
      find_saved_in_expr(&Expr::Ident(*rhs), saved);
    }

    BooleanExpr::Not(b) => {
      find_saved_in_boolean_expr(&b, saved);
    }

    _ => {}
  }
}

fn find_saved_in_expr(expr: &Expr, saved: &mut SavedMap) {
  match expr {
    Expr::Ident(p) => {
      if let Some(si) = saved.map.get_mut(&p) {
        let mut sip = si.last_mut().unwrap();
        if sip.marked {
          let px = sip.param || saved.saved.get(&p).cloned().unwrap_or(false); 
          saved.saved.insert(*p, px);
        }
      }
    }
    Expr::Binary(lhs, op, rhs) => {
      find_saved_in_expr(&lhs, saved);
      find_saved_in_expr(&rhs, saved);
    }
    Expr::Unary(op, rhs) => {
      find_saved_in_expr(&rhs, saved);
    }
    _ => {}
  }
}

fn find_saved_in_param(expr: &Expr, saved: &mut SavedMap) {
  match expr {
    Expr::Ident(p) => {
      if let Some(si) = saved.map.get_mut(&p) {
        let mut sip = si.last_mut().unwrap();
        if sip.marked || sip.param {
          let px = sip.param || saved.saved.get(&p).cloned().unwrap_or(false); 
          saved.saved.insert(*p, px);
        }
      }
    }
    Expr::Binary(lhs, op, rhs) => {
      find_saved_in_param(&lhs, saved);
      find_saved_in_param(&rhs, saved);
    }
    Expr::Unary(op, rhs) => {
      find_saved_in_param(&rhs, saved);
    }
    _ => {}
  }
}
