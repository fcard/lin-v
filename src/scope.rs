use crate::ast::*;
use crate::machine_ast::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Var {
  LocalReg(Register, GlobalType),
  LocalStack(i16, GlobalType),
  Global(GlobalType),
  Const(EvaluatedConstValue, GlobalType),
  Function(Symbol),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
  variables: HashMap<Symbol, Var>,
  previous: Option<Box<Scope>>,
}

impl Scope {
  pub fn new() -> Self {
    return Scope {
      variables: HashMap::new(),
      previous: None,
    };
  }

  pub fn get(&self, name: &Symbol) -> Option<&Var> {
    if let Some(var) = self.variables.get(name) {
      return Some(var);
    } else if let Some(prev) = &self.previous {
      return prev.get(name);
    } else {
      return None;
    }
  }

  pub fn current(&self) -> HashMap<Symbol, Var> {
    return self.variables.clone();
  }

  pub fn insert(&mut self, name: Symbol, var: Var) {
    self.variables.insert(name, var);
  }

  pub fn remove(&mut self, name: &Symbol) -> Option<Var> {
    return self.variables.remove(name);
  }

  pub fn current_contains_key(&self, name: &Symbol) -> bool {
    return self.variables.contains_key(name);
  }

  pub fn contains_key(&self, name: &Symbol) -> bool {
    if self.variables.contains_key(name) {
      return true;
    } else if let Some(prev) = &self.previous {
      return prev.contains_key(name);
    } else {
      return false;
    }
  }

  pub fn push(self) -> Scope {
    return Scope {
      variables: HashMap::new(),
      previous: Some(Box::new(self))
    }
  }

  pub fn pop(self) -> Option<Scope> {
    return self.previous.and_then(|x| Some(*x));
  }
}

