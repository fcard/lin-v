use crate::Opts;
use crate::ast::*;
use crate::scope::*;
use std::collections::{HashMap,HashSet};

#[derive(Clone,Debug)]
struct Variables {
  scope: Scope<bool>,
  names: HashMap<Symbol, String>,
  check_closures: bool,
}

impl Variables {
  fn new(check_closures: bool) -> Self {
    Variables {
      scope: Scope::new(),
      names: HashMap::new(),
      check_closures,
    }
  }

  fn getname(&self, sym: Symbol) -> String {
    return self.names.get(&sym).cloned().unwrap_or(format!("%{}", sym.0));
  }

  fn check_existence(&self, sym: Symbol) {
    if self.check_closures || !self.getname(sym).starts_with("#closure:") {
      if !self.scope.contains_key(&sym) {
        panic!("variable \"{}\" is not defined", self.getname(sym));
      }
    }
  }

  fn insert(&mut self, sym: Symbol) {
    if self.scope.current_contains_key(&sym) {
      panic!("variable \"{}\" already defined", self.getname(sym));
    }
    self.scope.insert(sym, true);
  }

  fn insert_label(&mut self, sym: Symbol) {
    if self.scope.current_contains_key(&sym) {
      panic!("name \"{}\" is already in use", self.getname(sym));
    }
    self.scope.insert(sym, true);
  }

  fn check_label_existence(&self, sym: Symbol) {
    if !self.scope.contains_key(&sym) {
      panic!("label \"{}\" is not defined", self.getname(sym));
    }
  }

  fn push(&mut self) {
    self.scope = self.scope.clone().push();
  }

  fn pop(&mut self) {
    self.scope = self.scope.clone().pop().unwrap();
  }
}


pub fn check_undefined(top: &Top, symbol_map: &HashMap<String, usize>, opt: &Opts) -> HashMap<Symbol,String> {
  return check_undefined_w(top, symbol_map, true, opt);
}

pub fn check_undefined_without_closures(top: &Top, symbol_map: &HashMap<String, usize>, opt: &Opts) -> HashMap<Symbol,String> {
  return check_undefined_w(top, symbol_map, false, opt);
}

fn check_undefined_w(top: &Top, symbol_map: &HashMap<String, usize>, check_closures: bool, opt: &Opts) -> HashMap<Symbol,String>  {
  let mut vars = Variables::new(check_closures);
  for (name, id) in symbol_map {
    vars.names.insert(Symbol(*id), name.clone());
  }

  for global in &top.data {
    vars.insert(global.name);
  }

  for global in &top.consts {
    vars.insert(global.name);
  }

  for function in &top.text {
    vars.insert(function.name);
  }

  if opt.nargs {
    vars.insert(top.nargs);
  }

  for function in &top.text {
    vars.push();
    for arg in &function.args {
      vars.insert(arg.1);
    }
    check_undefined_in_body(&function.body, &mut vars);
    vars.pop();
  }
  return vars.names;
}

fn check_undefined_in_body(body: &Vec<Statement>, vars: &mut Variables) {
  for stmt in body {
    match stmt {
      Statement::If(cond, then, elsc) => {
        check_undefined_in_boolean_expr(&cond, vars);
        vars.push();
        check_undefined_in_body(&then, vars);
        vars.pop();
        vars.push();
        check_undefined_in_body(&elsc, vars);
        vars.pop();
      }

      Statement::While(cond, body) => {
        check_undefined_in_boolean_expr(&cond, vars);
        vars.push();
        check_undefined_in_body(&body, vars);
        vars.pop();
      }

      Statement::ForInt(name, from, to, body) => {
        check_undefined_in_expr(&from, vars);
        check_undefined_in_expr(&to, vars);
        vars.push();
        vars.insert(*name);
        check_undefined_in_body(&body, vars);
        vars.pop();
      }

      Statement::Let(TypedSymbol(_, name), expr) => {
        check_undefined_in_expr(&expr, vars);
        vars.insert(*name);
      }

      Statement::LetMulti(names, expr) => {
        check_undefined_in_expr(&expr, vars);
        for TypedSymbol(_, name) in names {
          vars.insert(*name);
        }
      }

      Statement::LetArray(TypedSymbol(_, name), expr, _) => {
        check_undefined_in_expr(&expr, vars);
        vars.insert(*name);
      }

      Statement::LetBlock(TypedSymbol(_, name), expr, body) => {
        check_undefined_in_expr(&expr, vars);
        vars.push();
        vars.insert(*name);
        check_undefined_in_body(&body, vars);
        vars.pop();
      }

      Statement::LetMultiBlock(names, expr, body) => {
        check_undefined_in_expr(&expr, vars);
        vars.push();
        for TypedSymbol(_, name) in names {
          vars.insert(*name);
        }
        check_undefined_in_body(&body, vars);
        vars.pop();
      }

      Statement::LetBlockArray(TypedSymbol(_, name), expr, _, body) => {
        check_undefined_in_expr(&expr, vars);
        vars.push();
        vars.insert(*name);
        check_undefined_in_body(&body, vars);
        vars.pop();
      }

      Statement::Assignment(lvalue, _, expr) => {
        check_undefined_in_lvalue(&lvalue, vars);
        check_undefined_in_expr(&expr, vars);
      }

      Statement::ArrayAssignment(lvalue, index, _, expr) => {
        check_undefined_in_lvalue(&lvalue, vars);
        check_undefined_in_expr(&index, vars);
        check_undefined_in_expr(&expr, vars);
      }

      Statement::DerefArrayAssignment(lvalue, index, _, expr) => {
        check_undefined_in_lvalue(&lvalue, vars);
        check_undefined_in_expr(&index, vars);
        check_undefined_in_expr(&expr, vars);
      }

      Statement::Label(name) => {
        vars.insert_label(*name);
      }

      Statement::Goto(name) => {
        vars.check_label_existence(*name);
      }

      Statement::Return(values) => {
        for value in values {
          check_undefined_in_expr(&value, vars);
        }
      }

      Statement::Call(fex, args) => {
        check_undefined_in_expr(&fex, vars);
        for arg in args {
          check_undefined_in_expr(&arg, vars);
        }
      }

      Statement::System(_, args) => {
        for arg in args {
          check_undefined_in_expr(&arg, vars);
        }
      }

      Statement::Block(bbody) => {
        check_undefined_in_body(&bbody, vars);
      }

      _ => {}
    }
  }
}


fn check_undefined_in_expr(expr: &Expr, vars: &mut Variables) {
  match expr {
    Expr::Binary(lhs,_,rhs) => {
      check_undefined_in_expr(&lhs, vars);
      check_undefined_in_expr(&rhs, vars);
    }

    Expr::Unary(_,rhs) => {
      check_undefined_in_expr(&rhs, vars);
    }

    Expr::Boolean(b) => {
      check_undefined_in_boolean_expr(&b, vars);
    }

    Expr::Array(elements) => {
      for element in elements {
        check_undefined_in_expr(&element, vars);
      }
    }

    Expr::Closure(name) => {
      vars.check_existence(*name);
    }

    Expr::Loc(SymLoc(name,_,_)) => {
      vars.check_existence(*name);
    }

    Expr::LocIndex(SymLoc(name,_,_), SimpleIndex::Loc(SymLoc(index,_,_))) => {
      vars.check_existence(*name);
      vars.check_existence(*index);
    }

    Expr::LocIndex(SymLoc(name,_,_), _) => {
      vars.check_existence(*name);
    }

    Expr::Index(value, index) => {
      check_undefined_in_expr(value.as_ref(), vars);
      check_undefined_in_expr(index.as_ref(), vars);
    }

    Expr::Call(fex, args) => {
      check_undefined_in_expr(fex.as_ref(), vars);
      for arg in args {
        check_undefined_in_expr(&arg, vars);
      }
    }

    Expr::LValue(lvalue) => {
      check_undefined_in_lvalue(lvalue.as_ref(), vars);
    }

    Expr::Reference(lvalue) => {
      check_undefined_in_lvalue(lvalue.as_ref(), vars);
    }

    _ => {}
  }
}

fn check_undefined_in_lvalue(lvalue: &LValue, vars: &mut Variables) {
  match lvalue {
    LValue::Sym(name) => {
      vars.check_existence(*name);
    }

    LValue::Index(ll, index) => {
      check_undefined_in_lvalue(ll.as_ref(), vars);
      check_undefined_in_expr(&index, vars);
    }

    LValue::Dot(ll, _) => {
      check_undefined_in_lvalue(ll.as_ref(), vars);
    }
  }
}

fn check_undefined_in_boolean_expr(b: &BooleanExpr, vars: &mut Variables) {
  match b {
    BooleanExpr::Loc(SymLoc(name,_,_)) => {
      vars.check_existence(*name);
    }

    BooleanExpr::Comparison(lhs, _, rhs) => {
      check_undefined_in_expr(&lhs, vars);
      check_undefined_in_expr(&rhs, vars);
    }

    BooleanExpr::Chain(lhs, _, rhs) => {
      check_undefined_in_boolean_expr(&lhs, vars);
      check_undefined_in_boolean_expr(&rhs, vars);
    }

    BooleanExpr::Not(nb) => {
      check_undefined_in_boolean_expr(&nb, vars);
    }
    _ => {}
  }
}

