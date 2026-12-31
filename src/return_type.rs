use crate::ast::*;
use crate::scope::*;
use std::fmt::Debug;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct Types<T: PartialEq+Debug+Clone = GlobalType> {
  pub scope: Scope<T>,
  pub funcs: HashMap<Symbol, ReturnType>,
  pub structs: HashMap<Symbol, StructDef>,
  pub last_call: ReturnType,
}

impl<T: PartialEq+Debug+Clone> Types<T> {
  pub fn new(structs: HashMap<Symbol, StructDef>) -> Self {
    Types {
      scope: Scope::new(),
      funcs: HashMap::new(),
      structs,
      last_call: ReturnType::Init,
    }
  }

  pub fn insert(&mut self, n: Symbol, t: T) {
    self.scope.insert(n,t);
  }

  pub fn get(&self, n: &Symbol) -> Option<&T> {
    return self.scope.get(n);
  }

  pub fn contains_key(&self, n: &Symbol) -> bool {
    return self.scope.contains_key(n);
  }

  pub fn push(&mut self) {
    self.scope = self.scope.clone().push();
  }

  pub fn pop(&mut self) {
    self.scope = self.scope.clone().pop().unwrap();
  }
}

#[derive(Debug, Clone)]
struct DependencyState {
  ds: HashSet<Symbol>,
  ts: Scope<bool>,
}

impl DependencyState {
  fn new() -> Self {
    return DependencyState {
      ds: HashSet::new(),
      ts: Scope::new(),
    };
  }

  fn push(&mut self) {
    self.ts = self.ts.clone().push();
  }

  fn pop(&mut self) {
    self.ts = self.ts.clone().pop().unwrap();
  }
}

pub fn find_return_types(top: &mut Top) {
  let mut dep = DependencyState::new();
  let mut types = Types::new(top.structs.clone());
  for global in &top.data {
    dep.ts.insert(global.name, false);
    types.insert(global.name, global.gtype);
  }

  for global in &top.consts {
    dep.ts.insert(global.name, false);
    types.insert(global.name, global.ctype);
  }

  for function in &top.text {
    dep.ts.insert(function.name, true);
    types.insert(function.name, GlobalType::Function(function.name,1));
  }

  let mut indexes  = HashMap::new();
  let mut all_deps = HashMap::new();
  let mut i = 0;
  for function in &top.text {
    let mut d = dep.clone();
    for TypedSymbol(_,n) in &function.args {
      d.ts.insert(*n, false);
    }
    find_deps_in_body(&function.body, &mut d, None);
    indexes.insert(function.name, i);
    all_deps.insert(i, d.ds);
    i += 1;
  }

  let mut marked = HashSet::new();
  for fi in 0..top.text.len() {
    find_return_types_in_function(fi, top, &indexes, &mut types, &all_deps, &mut marked);
  }
}

pub fn find_return_types_in_function(index: usize, top: &mut Top, indexes: &HashMap<Symbol, usize>, ts: &mut Types, dep: &HashMap<usize, HashSet<Symbol>>, marked: &mut HashSet<usize>) {
  if !marked.contains(&index) {
    marked.insert(index);
    for d in dep.get(&index).unwrap() {
      let j = indexes.get(d).unwrap();
      find_return_types_in_function(*j, top, indexes, ts, &dep, marked);
    }
    let mut ts0 = ts.clone();
    let mut function = &mut top.text[index];
    for TypedSymbol(t,n) in &function.args {
      ts0.insert(*n, t.global_type());
    }
    function.return_type = find_return_types_in_body(&function.body, &mut ts0);
    ts.funcs.insert(function.name, function.return_type.clone());
  }
}

fn find_deps_in_body(body: &Vec<Statement>, dep: &mut DependencyState, letname: Option<Vec<Symbol>>) {
  dep.push();
  if let Some(n) = letname {
    for m in n {
      dep.ts.insert(m,false);
    }
  }
  fn slet(x: Symbol) -> Option<Vec<Symbol>> {
    return Some(vec![x]);
  }
  for stmt in body {
    match stmt {
      Statement::If(_, then, elsc) => {
        find_deps_in_body(&then, dep, None);
        find_deps_in_body(&elsc, dep, None);
      }

      Statement::While(_, body) => {
        find_deps_in_body(&body, dep, None);
      }

      Statement::ForInt(i,_,_,body) => {
        find_deps_in_body(&body, dep, slet(*i));
      }

      Statement::Let(TypedSymbol(_,n), expr) => {
        find_deps_in_expr(&expr, dep, false);
        dep.ts.insert(*n, false);
      }

      Statement::LetMulti(n, expr) => {
        find_deps_in_expr(&expr, dep, false);
        for m in n {
          dep.ts.insert(m.1, false);
        }
      }

      Statement::LetMultiBlock(n, expr, body) => {
        find_deps_in_expr(&expr, dep, false);
        find_deps_in_body(&body, dep, Some(n.iter().cloned().map(|x|x.1).collect()));
      }

      Statement::Assignment(_,_, expr) => {
        find_deps_in_expr(&expr, dep, false);
      }

      Statement::LetBlock(TypedSymbol(_,n), expr, body) => {
        find_deps_in_expr(&expr, dep, true);
        find_deps_in_body(&body, dep, slet(*n));
      }

      Statement::LetBlockArray(TypedSymbol(_,n), expr,_, body) => {
        find_deps_in_expr(&expr, dep, true);
        find_deps_in_body(&body, dep, slet(*n));
      }

      Statement::Call(fex, args) => {
        find_deps_in_expr(&fex, dep, false);
        for arg in args {
          find_deps_in_expr(&arg, dep, false);
        }
      }

      Statement::System(_, args) => {
        for arg in args {
          find_deps_in_expr(&arg, dep, false);
        }
      }

      Statement::Return(ret) => {
        for rx in ret {
          find_deps_in_expr(&rx, dep, false);
        }
      }

      _ => {}
    }
  }
  dep.pop();
}

fn find_deps_in_expr(expr: &Expr, dep: &mut DependencyState, in_let: bool) {
  match expr {
    Expr::Binary(lhs,_,rhs) => {
      find_deps_in_expr(&*lhs, dep, in_let);
      find_deps_in_expr(&*rhs, dep, in_let);
    }

    Expr::Unary(_,rhs) => {
      find_deps_in_expr(&*rhs, dep, in_let);
    }

    Expr::Malloc(ex) => {
      find_deps_in_expr(&*ex, dep, in_let);
    }

    Expr::Array(elements) => {
      for element in elements {
        find_deps_in_expr(&element, dep, in_let);
      }
    }

    Expr::Call(fex, args) => {
      find_deps_in_expr(&*fex, dep, in_let);
      for arg in args {
        find_deps_in_expr(&arg, dep, in_let);
      }
    }

    Expr::Closure(fname) => {
      dep.ds.insert(*fname);
    }

    Expr::Loc(SymLoc(name, _, _)) => {
      if *dep.ts.get(name).unwrap_or(&false) {
        dep.ds.insert(*name);
      }
    }

    Expr::LValue(lv) => {
      let name = lv.clone().sym();
      if *dep.ts.get(&name).unwrap_or(&false) {
        dep.ds.insert(name);
      }
    }

    _ => {}
  }
}

pub fn find_return_types_in_body(body: &Vec<Statement>, ts: &mut Types) -> ReturnType {
  let mut r = ReturnType::Init;
  for stmt in body {
    match stmt {
      Statement::If(_, then, elsc) => {
        ts.push();
        let r0 = find_return_types_in_body(&then, ts);
        ts.pop();

        ts.push();
        let r1 = find_return_types_in_body(&elsc, ts);
        ts.pop();

        r = r.join(r0.join(r1));
      }
      Statement::While(_, body) => {
        ts.push();
        let r0 = find_return_types_in_body(&body, ts);
        ts.pop();
        r = r.join(r0);
      }
      Statement::ForInt(_,_,_,body) => {
        ts.push();
        let r0 = find_return_types_in_body(&body, ts);
        ts.pop();

        r = r.join(r0);
      }

      Statement::Let(TypedSymbol(t,n), expr) => {
        if t.global_type() == GlobalType::Unknown {
          ts.insert(*n, find_expr_type(&expr,ts));
        } else {
          ts.insert(*n,t.global_type());
        }
      }

      Statement::LetMulti(ns, Expr::Call(fex, _)) => {
        match find_expr_type(&fex, &ts) {
          GlobalType::Function(name, _) | GlobalType::Closure(name,_) => {
            if let Some(ReturnType::Consistent(rt)) = ts.funcs.get(&name).cloned() {
              let mut i = 0;
              for n in ns {
                if n.0.global_type() == GlobalType::Unknown {
                  ts.insert(n.1, rt[i]);
                } else {
                  ts.insert(n.1, n.0.global_type());
                }
              }
              continue;
            } else {
              for n in ns {
                ts.insert(n.1, n.0.global_type());
              }
            }
          }
          _ => panic!("not a callable")
        }
      }

      Statement::LetMultiBlock(ns, Expr::Call(fex, _), body) => {
        ts.push();
        match find_expr_type(&fex, &ts) {
          GlobalType::Function(name, _) | GlobalType::Closure(name,_) => {
            if let Some(ReturnType::Consistent(rt)) = ts.funcs.get(&name).cloned() {
              let mut i = 0;
              for n in ns {
                if n.0.global_type() == GlobalType::Unknown {
                  ts.insert(n.1, rt[i]);
                } else {
                  ts.insert(n.1, n.0.global_type());
                }
              }
              continue;
            } else {
              for n in ns {
                ts.insert(n.1, n.0.global_type());
              }
            }
          }
          _ => panic!("not a callable")
        }
        let r0 = find_return_types_in_body(&body, ts);
        ts.pop();

        r = r.join(r0);
      }

      Statement::LetBlock(TypedSymbol(t,n), expr, body) => {
        ts.push();
        if t.global_type() == GlobalType::Unknown {
          ts.insert(*n, find_expr_type(&expr,ts));
        } else {
          ts.insert(*n,t.global_type());
        }
        let r0 = find_return_types_in_body(&body, ts);
        ts.pop();

        r = r.join(r0);
      }

      Statement::LetArray(TypedSymbol(t,n), expr, _) => {
        if t.global_type() == GlobalType::Unknown {
          ts.insert(*n, find_expr_type(&expr,ts));
        } else {
          ts.insert(*n,t.global_type().sref());
        }
      }

      Statement::LetBlockArray(TypedSymbol(t,n), expr, _, body) => {
        ts.push();
        if t.global_type() == GlobalType::Unknown {
          ts.insert(*n, find_expr_type(&expr,ts));
        } else {
          ts.insert(*n,t.global_type().sref());
        }
        let r0 = find_return_types_in_body(&body, ts);
        ts.pop();

        r = r.join(r0);
      }

      Statement::Return(ret) => {
        let mut rs = Vec::new();
        for rx in ret {
          rs.push(find_expr_type(&rx, ts));
        }
        r = r.join(ReturnType::Consistent(rs));
      }

      _ => {}
    }
  }
  return r;
}

fn into<T: Debug+Copy+Clone+PartialEq+Into<GlobalType>>(n: T) -> GlobalType
where GlobalType: From<T> {
  return <T as Into<GlobalType>>::into(n);
}

pub fn find_expr_type_in_call<T: Debug+Copy+Clone+PartialEq+Into<GlobalType>>(cexpr: &Expr, ts: &Types<T>) -> Vec<GlobalType>
where GlobalType: From<T> {
  match cexpr {
    Expr::Loc(SymLoc(name,_,_)) => {
      if let Some(n) = ts.get(&name) {
        match into(*n) {
          GlobalType::Closure(fname,_) => {
            if fname != Symbol(0) {
              return ts.funcs.get(&fname).unwrap().global_types();
            } else {
              return vec![GlobalType::Word(0)];
            }
          }
          GlobalType::Function(fname,_) => {
            if fname != Symbol(0) {
              return ts.funcs.get(&fname).unwrap_or(&ReturnType::Consistent(vec![GlobalType::Unknown])).global_types();
            } else {
              return vec![GlobalType::Word(0)];
            }
          }
          _ => panic!("not a callable")
        }
      } else {
        return ts.funcs.get(&name).unwrap().global_types();
      }
    }
    Expr::LValue(lvalue) => {
      match lvalue.as_ref() {
        LValue::Sym(name) => {
          return ts.funcs.get(&name).unwrap().global_types();
        }
        _ => todo!()
      }
    }
    a => {
      match find_expr_type(a, ts) {
        GlobalType::Closure(cname,_) => {
          return ts.funcs.get(&cname).unwrap().global_types();
        }
        GlobalType::Function(fname,_) => {
          return ts.funcs.get(&fname).unwrap().global_types();
        }
        _ => panic!("not a callable")
      }
    }
  }
}

pub fn find_expr_type<T: Debug+Copy+Clone+PartialEq+Into<GlobalType>>(expr: &Expr, ts: &Types<T>) -> GlobalType
where GlobalType: From<T> {
  match expr {
    Expr::Binary(_,_,_) => {
      return GlobalType::Word(0);
    }

    Expr::Unary(_,_) => {
      return GlobalType::Word(0);
    }

    Expr::Boolean(_) => {
      return GlobalType::Word(0);
    }

    Expr::Word(_) => {
      return GlobalType::Word(0);
    }

    Expr::Malloc(_) => {
      return GlobalType::Word(1);
    }

    Expr::SizeOf(_) => {
      return GlobalType::Word(0);
    }

    Expr::Array(elements) => {
      return find_expr_type(&elements[0], ts).sref();
    }

    Expr::Call(cexpr,_) => {
      return find_expr_type_in_call(cexpr.as_ref(), ts)[0];
    }

    Expr::Loc(SymLoc(name,_,_)) => {
      return into(*ts.get(&name).unwrap());
    }

    Expr::LocIndex(SymLoc(name,_,_), _) => {
      return into(*ts.get(&name).unwrap()).deref();
    }

    Expr::Index(p, _) => {
      return find_expr_type(p.as_ref(), ts).deref();
    }

    Expr::RefIndex(p, _) => {
      return find_expr_type(&Expr::LValue(p.clone()), ts);
    }

    Expr::Reference(p) => {
      return find_expr_type(&Expr::LValue(p.clone()), ts).sref();
    }

    Expr::LValue(lvalue) => {
      match lvalue.as_ref() {
        LValue::Sym(name) => {
          return into(*ts.get(&name).unwrap());
        }
        LValue::Index(ll,_) => {
          return find_expr_type(&Expr::LValue(ll.clone()), ts).deref();
        }
        LValue::Dot(ll,fieldname) => {
          let gt = find_expr_type(&Expr::LValue(ll.clone()), ts);
          match gt {
            GlobalType::Struct(name,0..=1) => {
              let field = gt.getfield(*fieldname, &ts.structs);
              return field.gtype;
            }
            _ => panic!("type has no fields"),
          }
        }
      }
    }

    Expr::Closure(name) => {
      return GlobalType::Closure(*name,1);
    }

    Expr::RefRefField(_,_,t) => {
      return t.sref();
    }

    Expr::Ret(i) => {
      if let ReturnType::Consistent(ts) = &ts.last_call {
        return ts[*i];
      } else {
        return GlobalType::Unknown;
      }
    }

    a => {panic!("{:?}", a)}
  }
}

