use crate::ast::*;
use std::collections::{HashMap,HashSet};

fn ELOC(p: Symbol) -> Expr {
  Expr::Loc(SymLoc(p, GlobalType::Word(0), 0))
}

struct SavedInfo {
  saved: bool,
  depth: usize,
  param: bool,
  marked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
  stack_vals: HashMap<usize, HashMap<Symbol, usize>>,
  stack_scope: Vec<usize>,
  stack_scope_last: usize,
}

impl Stack {
  pub fn new() -> Self {
    Stack {
      stack_vals: HashMap::new(),
      stack_scope: vec![0],
      stack_scope_last: 0,
    }
  }

  fn insert(&mut self, name: Symbol, value: usize) {
    let i = *self.stack_scope.last().unwrap();
    if !self.stack_vals.contains_key(&i) {
      self.stack_vals.insert(i, HashMap::new());
    }
    self.stack_vals.get_mut(&i).unwrap().insert(name, value);
  }

  pub fn get(&mut self, name: &Symbol) -> Option<&usize> {
    for i in self.stack_scope.iter().rev() {
      let p = self.stack_vals.get(i).and_then(|sc| sc.get(name));
      if p.is_some() {
        return p;
      }
    }
    return None;
  }

  pub fn push(&mut self) {
    self.stack_scope_last += 1;
    self.stack_scope.push(self.stack_scope_last);
  }

  pub fn pop(&mut self) {
    self.stack_scope.pop();
  }

  pub fn restart_scope(&mut self) {
    self.stack_scope_last = 0;
    self.stack_scope = vec![0];
  }
}

struct SavedMap {
  map: HashMap<Symbol, Vec<SavedInfo>>,
  args: Vec<Symbol>,
  saved: HashMap<Symbol,bool>,
  stack_vals: Stack,
  stack_last: usize,
  labels: HashMap<Symbol, HashSet<Symbol>>,
  structs: HashMap<Symbol, StructDef>,
  in_loop: usize,
  nargs: Symbol,
  nargs_required: bool,
}

pub fn find_saved(ast: &mut Top) {
  let nargs = ast.nargs;
  for function in &mut ast.text {
    let mut saved = SavedMap {
      map: HashMap::new(),
      args: Vec::new(),
      saved: HashMap::new(),
      stack_vals: Stack::new(),
      stack_last: 0,
      labels: HashMap::new(),
      structs: ast.structs.clone(),
      in_loop: 0,
      nargs: nargs,
      nargs_required: false,
    };
    saved.map.insert(nargs, vec![SavedInfo { saved: false, depth: 0, param: true, marked: false }]);
    find_saved_in_function(function, &mut saved);
    function.saved = saved.saved;
    function.stack = saved.stack_vals;
    function.stack_size = saved.stack_last;
    function.nargs_required = saved.nargs_required;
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
      Statement::Meta(Meta::StartLoop) => {
        saved.in_loop += 1;
      }
      Statement::Meta(Meta::EndLoop) => {
        saved.in_loop -= 1;
      }
      Statement::Meta(Meta::StartScope) => {
        saved.stack_vals.push();
      }
      Statement::Block(body) => {
        find_saved_in_body(body, saved, depth);
      }
      Statement::Meta(Meta::EndScope) => {
        saved.stack_vals.pop();
      }
      Statement::LetTemp(p, Type::Stack(GlobalType::Struct(name,k))) => {
        let n;
        let z;
        if *k == 0 {
          z = saved.structs.get(&name).unwrap().size;
        } else {
          z = 4
        }
        if z != 1 && saved.stack_last % 4 == 0 {
          n = saved.stack_last;
        } else {
          n = saved.stack_last + (4 - (saved.stack_last % 4));
        }
        saved.stack_vals.insert(*p, n);
        saved.stack_last = n + z;
      }

      Statement::LetTempArray(p, Type::Stack(GlobalType::Struct(name,k)), size) => {
        let n;
        let s = *size as usize;
        let z;
        if *k == 0 {
          z = saved.structs.get(&name).unwrap().size;
        } else {
          z = 4
        }
        if saved.stack_last % 4 == 0 {
          n = saved.stack_last;
        } else {
          n = saved.stack_last + (4 - (saved.stack_last % 4));
        }
        saved.stack_vals.insert(*p, n);
        saved.stack_last = n + 4 + z*s;
      }

      Statement::LetTempArray(p, Type::Stack(GlobalType::Word(_) | GlobalType::Function(_,_)), size) => {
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

      Statement::LetTemp(p, Type::Stack(GlobalType::Word(_) | GlobalType::Closure(_,_) | GlobalType::Function(_,_))) => {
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

      Statement::Label(label) => {
        saved.labels.insert(*label, HashSet::new());
      }

      Statement::Goto(label) => {
        if let Some(since) = saved.labels.get(&label).cloned() {
          for name in since {
            find_saved_in_expr(&ELOC(name), saved);
          }
        }
      }

      Statement::If(cond, body, elsc) => {
        find_saved_in_boolean_expr(&cond, saved);
        find_saved_in_body(&body, saved, depth+1);
        find_saved_in_body(&elsc, saved, depth+1);
      }

      Statement::CallLoc(sl @ SymLoc(name, GlobalType::Closure(_,_), _), params) => {
        find_saved_in_param(&Expr::Loc(*sl), saved);
        for param in params {
          find_saved_in_param(param, saved);
        }
        for i in 0..(params.len()+1).min(saved.args.len()) {
          let arg = saved.args[i];
          for since in saved.labels.values_mut() {
            since.insert(arg);
          }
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

      Statement::CallLoc(name, params) => {
        for param in params {
          find_saved_in_param(param, saved);
        }
        for i in 0..params.len().min(saved.args.len()) {
          let arg = saved.args[i];
          for since in saved.labels.values_mut() {
            since.insert(arg);
          }
          if let Some(si) = saved.map.get_mut(&arg) {
            let mut sip = si.last_mut().unwrap();
            sip.marked = true;
          }
        }

        for since in saved.labels.values_mut() {
          since.insert(saved.nargs);
        }
        if let Some(si) = saved.map.get_mut(&saved.nargs) {
          let mut sip = si.last_mut().unwrap();
          sip.marked = true;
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
        let minargs = match name {
          SystemFunction::WindowNew => 3,
          SystemFunction::SoundPlay => 4,
          _ => 0,
        };

        for param in params {
          find_saved_in_param(param, saved);
        }
        for i in 0..params.len().max(minargs).min(saved.args.len()) {
          let arg = saved.args[i];
          for since in saved.labels.values_mut() {
            since.insert(arg);
          }
          if let Some(si) = saved.map.get_mut(&arg) {
            let mut sip = si.last_mut().unwrap();
            sip.marked = true;
          }
        }
        for since in saved.labels.values_mut() {
          since.insert(saved.nargs);
        }
        if let Some(si) = saved.map.get_mut(&saved.nargs) {
          let mut sip = si.last_mut().unwrap();
          sip.marked = true;
        }
      }
      Statement::AssignmentLoc(SymLoc(name,_,_), value) => {
        if saved.in_loop == 0 && let Some(si) = saved.map.get_mut(&name) {
          let mut sip = si.last_mut().unwrap();
          sip.marked = false;
        }
        find_saved_in_expr(value, saved);
      }
      Statement::ArrayAssignmentLoc(SymLoc(name,_,_), SimpleIndex::Loc(SymLoc(index,_,_)), SymLoc(value,_,_)) => {
        find_saved_in_expr(&ELOC(*name), saved);
        find_saved_in_expr(&ELOC(*index), saved);
        find_saved_in_expr(&ELOC(*value), saved);
      }
      Statement::AssignmentRefField(SymLoc(name,_,_), _, _, value) => {
        find_saved_in_expr(&ELOC(*name), saved);
        find_saved_in_expr(value, saved);
      }
      Statement::ArrayAssignmentLoc(SymLoc(name,_,_), _, SymLoc(value,_,_)) => {
        find_saved_in_expr(&ELOC(*name), saved);
        find_saved_in_expr(&ELOC(*value), saved);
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
    BooleanExpr::Loc(SymLoc(p,_,_)) => {
      find_saved_in_expr(&ELOC(*p), saved);
    }

    BooleanExpr::Comparison(lhs, op, rhs) => {
      find_saved_in_expr(&lhs, saved);
      find_saved_in_expr(&rhs, saved);
    }

    BooleanExpr::ComparisonSym(lhs, op, rhs) => {
      find_saved_in_expr(&Expr::Loc(*lhs), saved);
      find_saved_in_expr(&Expr::Loc(*rhs), saved);
    }

    BooleanExpr::Not(b) => {
      find_saved_in_boolean_expr(&b, saved);
    }

    _ => {}
  }
}

fn find_saved_in_expr(expr: &Expr, saved: &mut SavedMap) {
  match expr {
    Expr::Loc(SymLoc(p,_,_)) if p == &saved.nargs => {
      saved.nargs_required = true;
      for since in saved.labels.values_mut() {
        since.insert(saved.nargs);
      }
      if let Some(si) = saved.map.get_mut(&saved.nargs) {
        if let Some(mut sip) = si.last_mut() {
          if sip.marked {
            saved.saved.insert(saved.nargs, true);
          }
        }
      }
    }
    Expr::Loc(SymLoc(p,_,_)) => {
      for since in saved.labels.values_mut() {
        since.insert(*p);
      }
      if let Some(si) = saved.map.get_mut(&p) {
        if let Some(mut sip) = si.last_mut() {
          if sip.marked {
            let px = sip.param || saved.saved.get(&p).cloned().unwrap_or(false); 
            saved.saved.insert(*p, px);
          }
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
    Expr::Ret(n) => {
      if *n < saved.args.len() {
        find_saved_in_param(&Expr::Loc(SymLoc(saved.args[*n], GlobalType::Unknown, 0)), saved);
      }
    }
    Expr::LocIndex(SymLoc(p,_,_), SimpleIndex::Loc(SymLoc(i,_,_))) => {
      find_saved_in_expr(&ELOC(*p), saved);
      find_saved_in_expr(&ELOC(*i), saved);
    }
    Expr::RefLocIndex(SymLoc(p,_,_), SimpleIndex::Loc(SymLoc(i,_,_))) => {
      find_saved_in_expr(&ELOC(*p), saved);
      find_saved_in_expr(&ELOC(*i), saved);
    }
    Expr::LocIndex(SymLoc(p,_,_), _) => {
      find_saved_in_expr(&ELOC(*p), saved);
    }
    Expr::RefLocIndex(SymLoc(p,_,_), _) => {
      find_saved_in_expr(&ELOC(*p), saved);
    }
    Expr::RefField(SymLoc(p,_,_), _, _) => {
      find_saved_in_expr(&ELOC(*p), saved);
    }
    Expr::RefRefField(SymLoc(p,_,_), _, _) => {
      find_saved_in_expr(&ELOC(*p), saved);
    }
    _ => {}
  }
}

fn find_saved_in_param(expr: &Expr, saved: &mut SavedMap) {
  match expr {
    Expr::Loc(SymLoc(p,_,_)) if p == &saved.nargs => {
      saved.nargs_required = true;
      for since in saved.labels.values_mut() {
        since.insert(saved.nargs);
      }
      if let Some(si) = saved.map.get_mut(&saved.nargs) {
        if let Some(mut sip) = si.last_mut() {
          if sip.marked {
            saved.saved.insert(saved.nargs, true);
          }
        }
      }
    }
    Expr::Loc(SymLoc(p,_,_)) => {
      for since in saved.labels.values_mut() {
        since.insert(*p);
      }
      if let Some(si) = saved.map.get_mut(&p) {
        if let Some(mut sip) = si.last_mut() {
          if sip.marked || sip.param {
            let px = sip.param || saved.saved.get(&p).cloned().unwrap_or(false); 
            saved.saved.insert(*p, px);
          }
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
    Expr::Ret(n) => {
      if *n < saved.args.len() {
        find_saved_in_param(&Expr::Loc(SymLoc(saved.args[*n], GlobalType::Unknown, 0)), saved);
      }
    }
    Expr::LocIndex(SymLoc(p,_,_), SimpleIndex::Loc(SymLoc(i,_,_))) => {
      find_saved_in_param(&ELOC(*p), saved);
      find_saved_in_param(&ELOC(*i), saved);
    }
    Expr::LocIndex(SymLoc(p,_,_), _) => {
      find_saved_in_param(&ELOC(*p), saved);
    }
    Expr::RefLocIndex(SymLoc(p,_,_), SimpleIndex::Loc(SymLoc(i,_,_))) => {
      find_saved_in_param(&ELOC(*p), saved);
      find_saved_in_param(&ELOC(*i), saved);
    }
    Expr::RefLocIndex(SymLoc(p,_,_), _) => {
      find_saved_in_param(&ELOC(*p), saved);
    }
    Expr::RefField(SymLoc(p,_,_), _, _) => {
      find_saved_in_param(&ELOC(*p), saved);
    }
    Expr::RefRefField(SymLoc(p,_,_), _, _) => {
      find_saved_in_param(&ELOC(*p), saved);
    }
    _ => {}
  }
}
