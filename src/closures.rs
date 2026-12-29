use crate::ast::*;
use crate::saved::*;
use crate::return_type::*;
use std::collections::{HashSet, HashMap};

#[derive(Clone)]
pub struct ClosureDef {
  name: Symbol,
  selv: Symbol,
  args: Vec<TypedSymbol>,
  captured: HashSet<Symbol>,
  body: Vec<Statement>
}

#[derive(Clone)]
struct ClsState {
  locals: Types<Type>,
  globals: HashSet<Symbol>,
  closures: HashMap<Symbol, ClosureDef>,
  functions: Vec<Function>,
  structs: Vec<StructDef>,
}

pub fn parse_closure(name: Symbol, selv: Symbol, params: Vec<TypedSymbol>, body: Expr) -> ClosureDef {
  let mut captured = HashSet::new();
  let mut locals = HashSet::new();
  for TypedSymbol(_,name) in &params {
    locals.insert(*name);
  }
  parse_closure_from_expr(body.clone(), &mut locals, &mut captured);
  return ClosureDef {
    name,
    selv,
    args: params,
    captured: captured,
    body: vec![Statement::Return(vec![body])],
  };
}

pub fn parse_long_closure(name: Symbol, selv: Symbol, params: Vec<TypedSymbol>, body: Vec<Statement>) -> ClosureDef {
  let mut captured = HashSet::new();
  let mut locals = HashSet::new();
  for TypedSymbol(_,name) in &params {
    locals.insert(*name);
  }
  parse_closure_from_body(body.clone(), &mut locals, &mut captured);
  return ClosureDef {
    name,
    selv,
    args: params,
    captured: captured,
    body,
  };
}

fn parse_closure_from_body(body: Vec<Statement>, locals: &mut HashSet<Symbol>, captured: &mut HashSet<Symbol>) {
  for stmt in body {
    match stmt {
      Statement::If(cond, then, elsc) => {
        parse_closure_from_boolean_expr(cond, locals, captured);
        parse_closure_from_body(then, locals, captured);
        parse_closure_from_body(elsc, locals, captured);
      }
      Statement::While(cond, body) => {
        parse_closure_from_boolean_expr(cond, locals, captured);
        parse_closure_from_body(body, locals, captured);
      }
      Statement::ForInt(name, from, to, body) => {
        parse_closure_from_expr(from, locals, captured);
        parse_closure_from_expr(to, locals, captured);
        locals.insert(name);
        parse_closure_from_body(body, locals, captured);
        locals.remove(&name);
      }
      Statement::Let(name, expr) => {
        parse_closure_from_expr(expr, locals, captured);
        locals.insert(name.1);
      }
      Statement::LetMulti(names, expr) => {
        parse_closure_from_expr(expr, locals, captured);
        for name in names {
          locals.insert(name.1);
        }
      }
      Statement::LetBlock(name, expr, body) => {
        parse_closure_from_expr(expr, locals, captured);
        locals.insert(name.1);
        parse_closure_from_body(body, locals, captured);
        locals.remove(&name.1);
      }
      Statement::LetArray(name, t, _) => {
        locals.insert(name.1);
      }
      Statement::LetBlockArray(name, _, _, body) => {
        locals.insert(name.1);
        parse_closure_from_body(body, locals, captured);
        locals.remove(&name.1);
      }
      Statement::LetMultiBlock(names, expr, body) => {
        parse_closure_from_expr(expr, locals, captured);
        for name in &names {
          locals.insert(name.1);
        }
        parse_closure_from_body(body, locals, captured);
        for name in names {
          locals.remove(&name.1);
        }
      }
      Statement::LetTemp(name, t) => {
        locals.insert(name);
      }
      Statement::LetTempArray(name, t, _) => {
        locals.insert(name);
      }
      Statement::Unlet(name) => {
        locals.remove(&name);
      }
      Statement::Return(values) => {
        for value in values {
          parse_closure_from_expr(value, locals, captured);
        }
      }
      Statement::Call(name, args) => {
        for arg in args {
          parse_closure_from_expr(arg, locals, captured);
        }
      }
      Statement::System(_, args) => {
        for arg in args {
          parse_closure_from_expr(arg, locals, captured);
        }
      }
      Statement::Assignment(_, _, expr) |
      Statement::ArrayAssignment(_, _, _, expr) |
      Statement::DerefArrayAssignment(_, _, _, expr) => {
        parse_closure_from_expr(expr, locals, captured);
      }
      _ => {}
    }
  }
}

fn parse_closure_from_expr(ast: Expr, locals: &mut HashSet<Symbol>, captured: &mut HashSet<Symbol>) {
  match ast {
    Expr::Binary(left, op, right) => {
      parse_closure_from_expr(*left, locals, captured);
      parse_closure_from_expr(*right, locals, captured);
    }
    Expr::Unary(op, rhs) => {
      parse_closure_from_expr(*rhs, locals, captured);
    }
    Expr::Boolean(bexpr) => {
      parse_closure_from_boolean_expr(bexpr, locals, captured);
    }
    Expr::LValue(lv) => {
      parse_closure_from_lvalue(*lv, locals, captured);
    }
    Expr::Array(array) => {
      for element in array {
        parse_closure_from_expr(element, locals, captured);
      }
    }
    Expr::Malloc(expr) => {
      parse_closure_from_expr(*expr, locals, captured);
    }
    Expr::Call(name, args) => {
      parse_closure_from_expr(*name, locals, captured);
      for arg in args {
        parse_closure_from_expr(arg, locals, captured);
      }
    }
    Expr::Index(array, index) => {
      parse_closure_from_expr(*array, locals, captured);
      parse_closure_from_expr(*index, locals, captured);
    }
    Expr::Loc(SymLoc(name,_,_)) => {
      if !locals.contains(&name) {
        captured.insert(name);
      }
    }
    Expr::LocIndex(SymLoc(name,_,_), SimpleIndex::Loc(SymLoc(index,_,_))) => {
      if !locals.contains(&name) {
        captured.insert(name);
      }
      if !locals.contains(&index) {
        captured.insert(index);
      }
    }
    Expr::LocIndex(SymLoc(name,_,_), _) => {
      if !locals.contains(&name) {
        captured.insert(name);
      }
    }
    Expr::Reference(lv) => {
      parse_closure_from_lvalue(*lv, locals, captured);
    }
    Expr::RefIndex(lv,index) => {
      parse_closure_from_lvalue(*lv, locals, captured);
      parse_closure_from_expr(*index, locals, captured);
    }
    _ => {}
  }
}

fn parse_closure_from_boolean_expr(ast: BooleanExpr, locals: &mut HashSet<Symbol>, captured: &mut HashSet<Symbol>) {
  match ast {
    BooleanExpr::Loc(SymLoc(name,_,_)) => {
      if !locals.contains(&name) {
        captured.insert(name);
      }
    }
    BooleanExpr::Comparison(lhs, op, rhs) => {
      parse_closure_from_expr(*lhs, locals, captured);
      parse_closure_from_expr(*rhs, locals, captured);
    }
    BooleanExpr::Chain(lhs, op, rhs) => {
      parse_closure_from_boolean_expr(*lhs, locals, captured);
      parse_closure_from_boolean_expr(*rhs, locals, captured);
    }
    BooleanExpr::Not(bexpr) => {
      parse_closure_from_boolean_expr(*bexpr, locals, captured);
    }
    _ => {}
  }
}

fn parse_closure_from_lvalue(ast: LValue, locals: &mut HashSet<Symbol>, captured: &mut HashSet<Symbol>) {
  match ast {
    LValue::Sym(name) => {
      if !locals.contains(&name) {
        captured.insert(name);
      }
    }
    LValue::Index(ll, index) => {
      parse_closure_from_expr(index, locals, captured);
      parse_closure_from_lvalue(*ll, locals, captured);
    }
    LValue::Dot(ll, _) => {
      parse_closure_from_lvalue(*ll, locals, captured);
    }
    _ => {}
  }
}

pub fn integrate_closures(top: &mut Top, closures: HashMap<Symbol, ClosureDef>) {
  let mut cls = ClsState {
    globals: HashSet::new(),
    closures,
    locals: Types::new(top.structs.clone()),
    functions: Vec::new(),
    structs: Vec::new(),
  };
  for global in &top.data {
    cls.globals.insert(global.name);
    cls.locals.insert(global.name, Type::Global(global.gtype));
  }
  for global in &top.consts {
    cls.globals.insert(global.name);
    cls.locals.insert(global.name, Type::Const(global.ctype));
  }
  for function in &top.text {
    cls.locals.insert(function.name, Type::Const(GlobalType::Function(function.name, 1)));
  }
  for function in &top.text {
    cls.locals.push();
    for TypedSymbol(t,n) in &function.args {
      cls.locals.insert(*n, *t);
    }
    integrate_closures_from_body(&function.body, &mut cls);
    cls.locals.pop();
  }
  for st in cls.structs {
    top.structs.insert(st.name, st);
  }
  for func in cls.functions {
    top.text.push(func);
  }
}

fn integrate_closures_from_body(body: &Vec<Statement>, cls: &mut ClsState) {
  for stmt in body {
    match stmt {
      Statement::If(cond, then, elsc) => {
        integrate_closures_from_boolean_expr(&cond, cls);
        cls.locals.push(); 
        integrate_closures_from_body(&then, cls);
        cls.locals.pop(); 
        cls.locals.push(); 
        integrate_closures_from_body(&elsc, cls);
        cls.locals.pop(); 
      }
      Statement::While(cond, body) => {
        integrate_closures_from_boolean_expr(&cond, cls);
        cls.locals.push(); 
        integrate_closures_from_body(&body, cls);
        cls.locals.pop(); 
      }
      Statement::ForInt(name, from, to, body) => {
        integrate_closures_from_expr(&from, cls);
        integrate_closures_from_expr(&to, cls);
        cls.locals.push(); 
        cls.locals.insert(*name, Type::Reg(GlobalType::Word(0))); 
        integrate_closures_from_body(&body, cls);
        cls.locals.pop(); 
      }
      Statement::Let(name, expr) => {
        integrate_closures_from_expr(&expr, cls);
        if name.0.global_type() == GlobalType::Unknown {
          let p = name.0.subs(find_expr_type(&expr, &mut cls.locals));
          cls.locals.insert(name.1, p);
        } else {
          cls.locals.insert(name.1, name.0);
        }
      }
      Statement::LetBlock(name, expr, body) => {
        integrate_closures_from_expr(&expr, cls);
        cls.locals.push(); 
        if name.0.global_type() == GlobalType::Unknown {
          let p = name.0.subs(find_expr_type(&expr, &mut cls.locals));
          cls.locals.insert(name.1, p);
        } else {
          cls.locals.insert(name.1, name.0);
        }
        integrate_closures_from_body(&body, cls);
        cls.locals.pop(); 
      }
      Statement::LetArray(name, expr, _) => {
        if name.0.global_type() == GlobalType::Unknown {
          let p = name.0.subs(find_expr_type(&expr, &mut cls.locals));
          cls.locals.insert(name.1, p);
        } else {
          cls.locals.insert(name.1, name.0.sref());
        }
      }
      Statement::LetBlockArray(name, expr, _, body) => {
        cls.locals.push(); 
        if name.0.global_type() == GlobalType::Unknown {
          let p = name.0.subs(find_expr_type(&expr, &mut cls.locals));
          cls.locals.insert(name.1, p);
        } else {
          cls.locals.insert(name.1, name.0.sref());
        }
        integrate_closures_from_body(&body, cls);
        cls.locals.pop(); 
      }
      Statement::LetTemp(name, t) => {
        cls.locals.insert(*name, *t);
      }
      Statement::LetTempArray(name, t, _) => {
        cls.locals.insert(*name, t.sref());
      }
      Statement::Unlet(name) => {
        //cls.locals.remove(&name); 
      }
      Statement::Return(values) => {
        for value in values {
          integrate_closures_from_expr(value, cls);
        }
      }
      Statement::Call(name, args) => {
        for arg in args {
          integrate_closures_from_expr(arg, cls);
        }
      }
      Statement::System(_, args) => {
        for arg in args {
          integrate_closures_from_expr(arg, cls);
        }
      }
      Statement::Assignment(_, _, expr) |
      Statement::ArrayAssignment(_, _, _, expr) |
      Statement::DerefArrayAssignment(_, _, _, expr) => {
        integrate_closures_from_expr(&expr, cls);
      }
      _ => {}
    }
  }
}

fn make_closure_structures(name: Symbol, cls: &mut ClsState) {
  let locals = cls.locals.clone();
  let mut c = cls.closures.get_mut(&name).unwrap().clone();
  for TypedSymbol(t,n) in &c.args {
    cls.locals.insert(*n, *t);
  }
  integrate_closures_from_body(&c.body, cls);
  cls.locals = locals;
  let mut args = c.args.clone();
  let mut body = Vec::new();
  let mut fields = HashMap::new();
  let mut field_order = Vec::new();
  args.insert(0, TypedSymbol(Type::Reg(GlobalType::Struct(name, 1)), c.selv));
  for capsym in &c.captured {
    if let Some(t) = cls.locals.get(capsym) {
      match t {
        Type::Reg(_) | Type::Stack(_) => {
          field_order.push(*capsym);
          fields.insert(*capsym, Field { gtype: t.global_type(), offset: 0 });
          let getfield = Expr::LValue(Box::new(LValue::Dot(Box::new(LValue::Sym(c.selv)), *capsym)));
          body.push(Statement::Let(TypedSymbol(*t,*capsym), getfield));
        }
        _ => {}
      }
    }
  }
  body.append(&mut c.body);
  cls.functions.push(Function { name, args, body, saved: HashMap::new(), stack: Stack::new(), stack_size: 0, return_type: ReturnType::Unknown, nargs_required: false });
  cls.structs.push(StructDef { name, fields, field_order, size: 0 });
}

fn integrate_closures_from_expr(ast: &Expr, cls: &mut ClsState) {
  match ast {
    Expr::Binary(left, op, right) => {
      integrate_closures_from_expr(&*left, cls);
      integrate_closures_from_expr(&*right, cls);
    }
    Expr::Unary(op, rhs) => {
      integrate_closures_from_expr(&*rhs, cls);
    }
    Expr::Boolean(bexpr) => {
      integrate_closures_from_boolean_expr(bexpr, cls);
    }
    Expr::LValue(lv) => {
      integrate_closures_from_lvalue(&*lv, cls);
    }
    Expr::Array(array) => {
      for element in array {
        integrate_closures_from_expr(element, cls);
      }
    }
    Expr::Closure(name) => {
      make_closure_structures(*name, cls);
    }
    Expr::Malloc(expr) => {
      integrate_closures_from_expr(&*expr, cls);
    }
    Expr::Call(name, args) => {
      integrate_closures_from_expr(&*name, cls);
      for arg in args {
        integrate_closures_from_expr(arg, cls);
      }
    }
    Expr::Index(array, index) => {
      integrate_closures_from_expr(&*array, cls);
      integrate_closures_from_expr(&*index, cls);
    }
    Expr::Reference(lv) => {
      integrate_closures_from_lvalue(&*lv, cls);
    }
    Expr::RefIndex(lv,index) => {
      integrate_closures_from_lvalue(&*lv, cls);
      integrate_closures_from_expr(&*index, cls);
    }
    _ => {}
  }
}

fn integrate_closures_from_boolean_expr(ast: &BooleanExpr, cls: &mut ClsState) {
  match ast {
    BooleanExpr::Comparison(lhs, op, rhs) => {
      integrate_closures_from_expr(&*lhs, cls);
      integrate_closures_from_expr(&*rhs, cls);
    }
    BooleanExpr::Chain(lhs, op, rhs) => {
      integrate_closures_from_boolean_expr(&*lhs, cls);
      integrate_closures_from_boolean_expr(&*rhs, cls);
    }
    BooleanExpr::Not(bexpr) => {
      integrate_closures_from_boolean_expr(&bexpr, cls);
    }
    _ => {}
  }
}

fn integrate_closures_from_lvalue(ast: &LValue, cls: &mut ClsState) {
  match ast {
    LValue::Index(ll, index) => {
      integrate_closures_from_expr(index, cls);
      integrate_closures_from_lvalue(&*ll, cls);
    }
    LValue::Dot(ll, _) => {
      integrate_closures_from_lvalue(&*ll, cls);
    }
    _ => {}
  }
}
