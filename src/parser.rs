use pest::{*, iterators::*, error::*};
use pest_derive::*;
use crate::ast::*;
use std::collections::HashMap;

#[derive(Parser)]
#[grammar = "grammar.pest"]
struct LinvParser;

fn get_symbol(name: String, symbol_map: &mut HashMap<String, usize>) -> Symbol {
  if symbol_map.contains_key(&name) {
    return Symbol(*symbol_map.get(&name).unwrap())
  } else {
    let n = symbol_map.len();
    symbol_map.insert(name, n);
    return Symbol(n);
  }
}

pub fn parse(src: &str) -> Result<(Top, HashMap<String,usize>), Error<Rule>> {
  let mut symbol_map = HashMap::new();
  macro_rules! get_next_symbol {
    ($x: expr) => {
      get_symbol(($x).next().unwrap().as_str().to_string(), &mut symbol_map)
    };
  }

  macro_rules! get_symbol {
    ($x: expr) => {
      get_symbol(($x).as_str().to_string(), &mut symbol_map)
    };
  }

  let mut top = Top { text: Vec::new(), data: Vec::new() };
  let pairs = LinvParser::parse(Rule::Program, src).unwrap();
  for pair in pairs {
    match pair.as_rule() {
      Rule::GlobalDefinition => {
        let mut xs = pair.into_inner();
        let name = get_next_symbol!(xs);
        let value;
        let gtype;
        let value_pair = xs.next().unwrap();
        match value_pair.as_rule() {
          Rule::Word => {
            let n = build_ast_from_word(value_pair.into_inner());
            value = GlobalValue::Word(vec![n]);
            gtype = GlobalType::Word;
          }
          Rule::WordArray => {
            let n = build_ast_from_word_array(value_pair.into_inner());
            value = GlobalValue::Word(n);
            gtype = GlobalType::Word;
          }
          Rule::Byte => {
            let n = build_ast_from_byte(value_pair.into_inner());
            value = GlobalValue::Byte(vec![n]);
            gtype = GlobalType::Byte;
          }
          Rule::ByteArray => {
            let n = build_ast_from_byte_array(value_pair.into_inner());
            value = GlobalValue::Byte(n);
            gtype = GlobalType::Byte;
          }
          Rule::String => {
            let s = build_ast_from_string(value_pair.into_inner());
            value = GlobalValue::String(s);
            gtype = GlobalType::String;
          }
          _ => unreachable!()
        }
        top.data.push(GlobalDef {
          name, gtype, value
        });
      }

      Rule::FunctionDefinition => {
        let mut xs = pair.into_inner();
        let name = get_next_symbol!(xs);
        let mut args = Vec::new();
        let mut body = Vec::new();
        while let Some(npair) = xs.next() {
          match npair.as_rule() {
            Rule::Params => {
              let mut npairs = npair.into_inner();
              while let Some(ident) = npairs.next() {
                args.push(get_symbol!(ident));
              }
            }
            Rule::Statement => {
              body.push(build_ast_from_statement(npair.into_inner(), &mut symbol_map));
            }
            Rule::EOI => {}
            _ => unreachable!()
          }
        }
        top.text.push(Function {
          name, args, body, saved: HashMap::new()
        });
      }
      Rule::EOI => {}
      _ => unreachable!()
    }
  }
  return Ok((top, symbol_map));
}

fn build_ast_from_word(mut pair: Pairs<Rule>) -> Word {
  let word = pair.next().unwrap();
  match word.as_rule() {
    Rule::UnsignedWord => {
      return Word::Unsigned(word.as_str().parse().unwrap());
    }
    Rule::SignedWord => {
      return Word::Signed(word.as_str().parse().unwrap());
    }
    _ => unreachable!()
  }
}

fn build_ast_from_byte(mut pair: Pairs<Rule>) -> Byte {
  let byte = pair.next().unwrap();
  match byte.as_rule() {
    Rule::UnsignedByte => {
      return Byte::Unsigned(byte.as_str().parse().unwrap());
    }
    Rule::SignedByte => {
      return Byte::Signed(byte.as_str().parse().unwrap());
    }
    _ => unreachable!()
  }
}

fn build_ast_from_string(mut pair: Pairs<Rule>) -> String {
  return pair.next().unwrap().as_str().to_string();
}

fn build_ast_from_word_array(mut pair: Pairs<Rule>) -> Vec<Word> {
  let mut words = Vec::new();
  while let Some(word) = pair.next() {
    words.push(build_ast_from_word(Pairs::single(word)));
  }
  return words;
}

fn build_ast_from_byte_array(mut pair: Pairs<Rule>) -> Vec<Byte> {
  let mut bytes = Vec::new();
  while let Some(byte) = pair.next() {
    bytes.push(build_ast_from_byte(Pairs::single(byte)));
  }
  return bytes;
}

fn build_ast_from_statement(mut pair: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> Statement {
  macro_rules! get_next_symbol {
    ($x: expr) => {
      get_symbol(($x).next().unwrap().as_str().to_string(), symbol_map)
    };
  }

  let npair = pair.next().unwrap();
  match npair.as_rule() {
    Rule::IfStatement => {
      let mut stmt = npair.into_inner();
      let condition = build_ast_from_boolean_expr(stmt.next().unwrap().into_inner(), symbol_map);
      let body = build_ast_from_body(stmt, symbol_map);
      return Statement::If(condition, body);
    }
    Rule::WhileLoop => {
      let mut stmt = npair.into_inner();
      let condition = build_ast_from_boolean_expr(stmt.next().unwrap().into_inner(), symbol_map);
      let body = build_ast_from_body(stmt, symbol_map);
      return Statement::While(condition, body);
    }
    Rule::ForLoop => {
      let lp = npair.into_inner().next().unwrap();
      match lp.as_rule() {
        Rule::ForLoopInt => {
          let mut stmt = lp.into_inner();
          let name = get_next_symbol!(stmt);
          let from = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
          let to = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
          let body = build_ast_from_body(stmt, symbol_map);
          return Statement::ForInt(name, from, to, body);
        }
        Rule::ForLoopArray => {
          let mut stmt = lp.into_inner();
          let name = get_next_symbol!(stmt);
          let array = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
          let body = build_ast_from_body(stmt, symbol_map);
          return Statement::ForArray(name, array, body);
        }
        _ => unreachable!()
      }
    }
    Rule::LetStatement => {
      let mut stmt = npair.into_inner();
      let name = build_ast_from_typed_ident(stmt.next().unwrap().into_inner(), symbol_map);
      let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
      if let Some(body_pair) = stmt.next() {
        let body = build_ast_from_body(body_pair.into_inner(), symbol_map);
        return Statement::LetBlock(name, value, body);
      } else {
        return Statement::Let(name, value);
      }
    }

    Rule::Assignment => {
      let mut stmt = npair.into_inner();
      let name = get_next_symbol!(stmt);
      let op_pair = stmt.next().unwrap();
      let op = match op_pair.as_str() {
        "="  => AssignmentOperator::Eq,
        "+=" => AssignmentOperator::Add,
        "-=" => AssignmentOperator::Sub,
        "*=" => AssignmentOperator::Mul,
        "/=" => AssignmentOperator::Div,
        "<<=" => AssignmentOperator::LSh,
        ">>=" => AssignmentOperator::RSh,
        "|=" => AssignmentOperator::Or,
        "&=" => AssignmentOperator::And,
        _ => unreachable!()
      };
      let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
      return Statement::Assignment(name, op, value);
    }

    Rule::Return => {
      let mut stmt = npair.into_inner();
      let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), symbol_map);
      return Statement::Return(value);
    }

    Rule::Label => {
      let mut stmt = npair.into_inner();
      let label = get_next_symbol!(stmt);
      return Statement::Label(label);
    }

    Rule::Goto => {
      let mut stmt = npair.into_inner();
      let label = get_next_symbol!(stmt);
      return Statement::Goto(label);
    }

    Rule::FunctionCall => {
      let mut stmt = npair.into_inner();
      let name = get_next_symbol!(stmt);
      let mut args = Vec::new();
      while let Some(arg) = stmt.next() {
        args.push(build_ast_from_expr(arg.into_inner(), symbol_map));
      }
      return Statement::Call(name, args);
    }

    Rule::SystemCall => {
      let mut stmt = npair.into_inner();
      let name = stmt.next().unwrap();
      let sname = match name.as_str() {
        "print" => SystemFunction::Print,
        "exit" => SystemFunction::Exit,
        _ => panic!("invalid system function name")
      };
      let mut args = Vec::new();
      while let Some(arg) = stmt.next() {
        args.push(build_ast_from_expr(arg.into_inner(), symbol_map));
      }
      return Statement::System(sname, args);
    }

    _ => unreachable!()
  }
}

fn build_ast_from_expr(mut pairs: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> Expr {
  let expair = pairs.next().unwrap();
  match expair.as_rule() {
    Rule::Identifier => {
      let name = get_symbol(expair.as_str().to_string(), symbol_map);
      return Expr::Ident(name);
    }
    Rule::StartsWithTerm => {
      let mut expr = expair.into_inner();
      let lhs = build_ast_from_term(expr.next().unwrap().into_inner(), symbol_map);
      if !expr.is_empty() {
        let bop = expr.next().unwrap();
        let rhs = build_ast_from_term(expr.next().unwrap().into_inner(), symbol_map);
        let op = match bop.as_str() {
          "+" => BinaryOperator::Add,
          "-" => BinaryOperator::Sub,
          "*" => BinaryOperator::Mul,
          "/" => BinaryOperator::Div,
          "%" => BinaryOperator::Rem,
          "<<" => BinaryOperator::LSh,
          ">>" => BinaryOperator::RSh,
          "|" => BinaryOperator::Or,
          "&" => BinaryOperator::And,
          "==" => BinaryOperator::Cmp(ComparisonOperator::Eq),
          "!=" => BinaryOperator::Cmp(ComparisonOperator::NEq),
          "<" => BinaryOperator::Cmp(ComparisonOperator::Lt),
          "<=" => BinaryOperator::Cmp(ComparisonOperator::LEq),
          ">" => BinaryOperator::Cmp(ComparisonOperator::Gt),
          ">=" => BinaryOperator::Cmp(ComparisonOperator::GEq),
          "||" => BinaryOperator::Chain(BooleanChainOperator::Or),
          "&&" => BinaryOperator::Chain(BooleanChainOperator::And),
           _ => unreachable!()
        };
        return Expr::Binary(Box::new(lhs), op, Box::new(rhs));
      } else {
        return lhs;
      }
    }
    Rule::UnaryExpr => {
      let mut expr = expair.into_inner();
      let bop = expr.next().unwrap();
      let rhs = build_ast_from_term(expr.next().unwrap().into_inner(), symbol_map);
      let op = match bop.as_str() {
        "-" => UnaryOperator::Neg,
        "!" => UnaryOperator::Not,
        "~" => UnaryOperator::BNot,
         _ => unreachable!()
      };
      return Expr::Unary(op, Box::new(rhs));
    }
    Rule::BooleanExpr => {
      let boolean = build_ast_from_boolean_expr(expair.into_inner(), symbol_map);
      return Expr::Boolean(boolean);
    }
    _ => unreachable!()
  }
}

fn build_ast_from_term(mut pairs: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> Expr {
  let expair = pairs.next().unwrap();
  match expair.as_rule() {
    Rule::IdentifierOrFunctionCall => {
      let mut func = expair.into_inner();
      let name = get_symbol(func.next().unwrap().as_str().to_string(), symbol_map);
      let mut args = Vec::new();
      if let Some(mut fargs) = func.next().and_then(|x| Some(x.into_inner())) {
        while let Some(arg) = fargs.next() {
          args.push(build_ast_from_expr(arg.into_inner(), symbol_map));
        }
        return Expr::Call(name, args);
      } else {
        return Expr::Ident(name);
      }
    }
    Rule::Word => {
      let word = build_ast_from_word(expair.into_inner());
      return Expr::Word(word);
    }
    Rule::Expr => {
      return build_ast_from_expr(expair.into_inner(), symbol_map);
    }
    _ => unreachable!()
  }
}

fn build_ast_from_typed_ident(mut pairs: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> TypedSymbol {
  let ntyp = pairs.next().unwrap();
  let name = pairs.next().unwrap();

  let sym = get_symbol(name.as_str().to_string(), symbol_map);
  let typ = match ntyp.as_str() {
    "reg" => Type::RegWord,
    "ptr" => Type::PtrWord,
    "reg byte" => Type::RegByte,
    "ptr byte" => Type::PtrByte,
    _ => unreachable!()
  };
  return TypedSymbol(typ, sym);
}

fn build_ast_from_boolean_expr(mut pairs: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> BooleanExpr {
  let expair = pairs.next().unwrap();
  match expair.as_rule() {
    Rule::Identifier => {
      let name = get_symbol(expair.as_str().to_string(), symbol_map);
      return BooleanExpr::Ident(name);
    }
    Rule::BooleanLiteral => {
      let lit = expair.as_str() == "true";
      return BooleanExpr::Literal(lit);
    }
    Rule::AtomicBooleanExpr => {
      return build_ast_from_boolean_expr(expair.into_inner(), symbol_map);
    }
    Rule::BooleanExpr => {
      return build_ast_from_boolean_expr(expair.into_inner(), symbol_map);
    }
    Rule::BinaryBooleanExpr => {
      let mut expr = expair.into_inner();
      let lhs = build_ast_from_term(expr.next().unwrap().into_inner(), symbol_map);
      let bop = expr.next().unwrap();
      let rhs = build_ast_from_term(expr.next().unwrap().into_inner(), symbol_map);
      let op = match bop.as_str() {
        "==" => ComparisonOperator::Eq,
        "!=" => ComparisonOperator::NEq,
        "<" => ComparisonOperator::Lt,
        "<=" => ComparisonOperator::LEq,
        ">" => ComparisonOperator::Gt,
        ">=" => ComparisonOperator::GEq,
         _ => unreachable!()
      };
      return BooleanExpr::Comparison(Box::new(lhs), op, Box::new(rhs));
    }
    Rule::ChainBooleanExpr => {
      let mut expr = expair.into_inner();
      let lhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), symbol_map);
      let bop = expr.next().unwrap();
      let rhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), symbol_map);
      let op = match bop.as_str() {
        "||" => BooleanChainOperator::Or,
        "&&" => BooleanChainOperator::And,
         _ => unreachable!()
      };
      return BooleanExpr::Chain(Box::new(lhs), op, Box::new(rhs));
    }
    Rule::UnaryBooleanExpr => {
      let mut expr = expair.into_inner();
      let rhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), symbol_map);
      return BooleanExpr::Not(Box::new(rhs));
    }
    _ => unreachable!()
  }
}

fn build_ast_from_body(mut pairs: Pairs<Rule>, symbol_map: &mut HashMap<String, usize>) -> Vec<Statement> {
  let mut body = Vec::new();
  for pair in pairs {
    body.push(build_ast_from_statement(pair.into_inner(), symbol_map));
  }
  return body;
}

