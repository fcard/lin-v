use pest::{Parser, iterators::*, error::*};
use pest_derive::*;
use crate::Opts;
use crate::ast::*;
use crate::closures::*;
use crate::check_undefined::*;
use crate::saved::*;
use std::collections::HashMap;
use std::fs::read_to_string;
use std::path::{PathBuf, Path};
use std::fs::File;
use std::io::Read;

#[cfg(feature = "graphics")]
use image::{Pixel,Pixels};

#[derive(Parser)]
#[grammar = "grammar.pest"]
struct LinvParser;

fn get_symbol(name: String, ps: &mut ParseState) -> Symbol {
  if ps.symbol_map.contains_key(&name) {
    return Symbol(*ps.symbol_map.get(&name).unwrap())
  } else {
    let n = ps.symbol_map.len();
    ps.symbol_map.insert(name, n);
    return Symbol(n);
  }
}

struct ParseState {
  symbol_map: HashMap<String,usize>,
  define_map: HashMap<usize,Expr>,
  closures: HashMap<Symbol,ClosureDef>,
  string_literals: Vec<(String, Symbol)>,
  images: Vec<(Vec<u32>,Symbol)>,
  sounds: Vec<(Vec<u8>,Symbol)>,
  current_path: PathBuf,
}

pub fn parse(src: &str, mut path: PathBuf, stdlib: &HashMap<String, String>, opt: &Opts) -> Result<(Top, HashMap<String,usize>), Error<Rule>> {
  let cpath = PathBuf::from(path.parent().expect("non-empty path required"));
  let mut symbol_map = HashMap::new();
  let mut define_map = HashMap::new();
  let mut closures = HashMap::new();
  let mut string_literals = Vec::new();
  let mut images = Vec::new();
  let mut sounds = Vec::new();

  let mut parse_state = ParseState { symbol_map, define_map, closures, string_literals, images, sounds, current_path: cpath };
  let mut top = Top { text: Vec::new(), data: Vec::new(), consts: Vec::new(), structs: HashMap::new(), sounds: Vec::new(), nargs: Symbol(0) };
  parse_file(src, &mut top, &mut parse_state, stdlib);
  top.nargs = get_symbol(String::from("@nargs"), &mut parse_state);

  for (image_data, sym) in parse_state.images.clone() {
    top.data.push(GlobalDef {
      name: sym,
      gtype: GlobalType::Word(1),
      value: GlobalValue::Word(image_data.into_iter().map(|x| Word::Unsigned(x)).collect()),
    });
  }

  for (sound_data, sym) in parse_state.sounds.clone() {
    let n = top.sounds.len();
    top.data.push(GlobalDef {
      name: sym,
      gtype: GlobalType::Word(0),
      value: GlobalValue::Word(vec![Word::Unsigned(n as u32)]),
    });
    top.sounds.push(sound_data);
  }

  for (strlit, sym) in parse_state.string_literals.clone() {
    top.data.push(GlobalDef {
      name: sym,
      gtype: GlobalType::String(0),
      value: GlobalValue::String(strlit),
    });
  }

  check_undefined_without_closures(&top, &parse_state.symbol_map,opt);
  integrate_closures(&mut top, parse_state.closures);
  return Ok((top, parse_state.symbol_map));
}

fn parse_file(src: &str, top: &mut Top, ps: &mut ParseState, stdlib: &HashMap<String,String>) {
  macro_rules! get_next_symbol {
    ($x: expr) => {
      get_symbol(($x).next().unwrap().as_str().to_string(), ps)
    };
  }

  macro_rules! get_symbol {
    ($x: expr) => {
      get_symbol(($x).as_str().to_string(), ps)
    };
  }

  let pairs = LinvParser::parse(Rule::Program, src).unwrap();
  for pair in pairs {
    match pair.as_rule() {
      Rule::Directive => {
        let mut directive = pair.into_inner().next().unwrap();
        match directive.as_rule() {
          Rule::IncludeStdDirective => {
            let cpath = ps.current_path.clone();
            let path = build_ast_from_string(directive.into_inner().next().unwrap().into_inner());
            ps.current_path = PathBuf::from(".");
            let contents = stdlib.get(&path).expect("trying to include non-existent standard file");
            parse_file(&contents, top, ps, stdlib);
            ps.current_path = cpath;
          }
          Rule::IncludeDirective => {
            let cpath = ps.current_path.clone();
            let path = PathBuf::from(build_ast_from_string(directive.into_inner().next().unwrap().into_inner()));
            ps.current_path = PathBuf::from(Path::join(&cpath, &path).parent().expect("invalid path"));
            let contents = read_to_string(Path::join(&cpath, path)).unwrap();
            parse_file(&contents, top, ps, stdlib);
            ps.current_path = cpath;
          }
          Rule::DefineDirective => {
            let mut dirx = directive.into_inner();
            let name = get_next_symbol!(dirx);
            let expr = build_ast_from_expr(dirx, ps);
            ps.define_map.insert(name.0, expr);
          }
          _ => {
            unreachable!();
          } 
        }
      }

      Rule::StructDefinition => {
        let mut xs = pair.into_inner();
        let name = get_next_symbol!(xs);
        let mut fields = HashMap::new();
        let mut field_order = Vec::new();
        while !xs.is_empty() {
          let type_pair = xs.next().unwrap();
          let type_str = type_pair.as_str();
          let gtype = parse_type(type_str, ps);
          let fname = get_next_symbol!(xs);
          fields.insert(fname, Field { gtype, offset: 0 });
          field_order.push(fname);
        }
        top.structs.insert(name,
          StructDef { name, fields, field_order, size: 0 });
      }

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
            gtype = GlobalType::Word(0);
          }
          Rule::WordArray => {
            let n = build_ast_from_word_array(value_pair.into_inner());
            value = GlobalValue::Word(n);
            gtype = GlobalType::Word(1);
          }
          Rule::Byte => {
            let n = build_ast_from_byte(value_pair.into_inner());
            value = GlobalValue::Byte(vec![n]);
            gtype = GlobalType::Byte(0);
          }
          Rule::ByteArray => {
            let n = build_ast_from_byte_array(value_pair.into_inner());
            value = GlobalValue::Byte(n);
            gtype = GlobalType::Byte(1);
          }
          Rule::String => {
            let s = build_ast_from_string(value_pair.into_inner());
            value = GlobalValue::String(s);
            gtype = GlobalType::String(0);
          }
          _ => unreachable!()
        }
        top.data.push(GlobalDef {
          name, gtype, value
        });
      }

      Rule::ConstDefinition => {
        let mut xs = pair.into_inner();
        let ntyp = xs.next().unwrap();
        let ctype = match ntyp.as_str() {
          "word" => GlobalType::Word(0),
          "byte" => GlobalType::Byte(0),
          "string" => GlobalType::String(0),
          "function" => GlobalType::Function(Symbol(0),0),
          "closure" => GlobalType::Closure(Symbol(0),0),
          _ => {
            let refstr = ntyp.as_str().trim_start_matches("&");
            let refcnt = ntyp.as_str().len() - refstr.len();
            match refstr {
              "w" | "word" => GlobalType::Word(refcnt),
              "b" | "byte" => GlobalType::Byte(refcnt),
              "s" | "string" => GlobalType::String(refcnt),
              "f" | "function" => GlobalType::Function(Symbol(0),refcnt),
              "closure" => GlobalType::Closure(Symbol(0), refcnt),
              sname => GlobalType::Struct(get_symbol(String::from(sname), ps), refcnt)
            }
          }
        };
        let name = get_next_symbol!(xs);
        let expr = build_ast_from_expr(xs.next().unwrap().into_inner(), ps);
        let value = ConstValue::Unevaluated(expr);
        top.consts.push(ConstDef {
          name, ctype, value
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
              args = parse_params(npairs, ps);
            }
            Rule::Statement => {
              body.push(build_ast_from_statement(npair.into_inner(), ps));
            }
            Rule::EOI => {}
            Rule::COMMENT => {}
            _ => unreachable!()
          }
        }
        top.text.push(Function {
          name, args, body, saved: HashMap::new(),
          stack: Stack::new(), stack_size: 0, return_type: ReturnType::Unknown, nargs_required: false,
        });
      }
      Rule::EOI => {}
      Rule::COMMENT => {}
      _ => unreachable!()
    }
  }
}

fn build_ast_from_word(mut pair: Pairs<Rule>) -> Word {
  let word = pair.next().unwrap();
  match word.as_rule() {
    Rule::UnsignedWord => {
      let string = word.as_str();
      if string.starts_with("0x") {
        return Word::Unsigned(u32::from_str_radix(string.strip_prefix("0x").unwrap(), 16).unwrap());
      } else if string.starts_with("0b") {
        return Word::Unsigned(u32::from_str_radix(string.strip_prefix("0b").unwrap(), 2).unwrap());
      } else {
        return Word::Unsigned(string.parse().unwrap());
      }
    }
    Rule::SignedWord => {
      let string = word.as_str();
      if string.starts_with("0x") {
        return Word::Signed(i32::from_str_radix(string.strip_prefix("0x").unwrap(), 16).unwrap());
      } else if string.starts_with("0b") {
        return Word::Signed(i32::from_str_radix(string.strip_prefix("0b").unwrap(), 2).unwrap());
      } else {
        return Word::Signed(string.parse().unwrap());
      }
    }
    _ => panic!("{:?}", word.as_rule()) // unreachable!()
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
  return pair.as_str().to_string();
}

fn build_ast_from_word_array(mut pair: Pairs<Rule>) -> Vec<Word> {
  let mut p = pair.next().unwrap();
  if p.as_rule() == Rule::WordArrayElems {
    pair = p.into_inner();
    let mut words = Vec::new();
    while let Some(word) = pair.next() {
      words.push(build_ast_from_word(word.into_inner()));
    }
    return words;
  } else {
    pair = p.into_inner();
    let elem = build_ast_from_word(pair.next().unwrap().into_inner());
    let size = build_ast_from_word(pair.next().unwrap().into_inner());
    let words = match size {
      Word::Unsigned(n) => vec![elem; n as usize],
      Word::Signed(n)   => vec![elem; n as usize],
    };
    return words;
  }
}

fn build_ast_from_byte_array(mut pair: Pairs<Rule>) -> Vec<Byte> {
  let mut p = pair.next().unwrap();
  if p.as_rule() == Rule::ByteArrayElems {
    pair = p.into_inner();
    let mut bytes = Vec::new();
    while let Some(byte) = pair.next() {
      bytes.push(build_ast_from_byte(byte.into_inner()));
    }
    return bytes;
  } else {
    pair = p.into_inner();
    let elem = build_ast_from_byte(pair.next().unwrap().into_inner());
    let size = build_ast_from_word(pair.next().unwrap().into_inner());
    let bytes = match size {
      Word::Unsigned(n) => vec![elem; n as usize],
      Word::Signed(n)   => vec![elem; n as usize],
    };
    return bytes;
  }
}

fn build_ast_from_statement(mut pair: Pairs<Rule>, ps: &mut ParseState) -> Statement {
  macro_rules! get_next_symbol {
    ($x: expr) => {
      get_symbol(($x).next().unwrap().as_str().to_string(), ps)
    };
  }

  let npair = pair.next().unwrap();
  match npair.as_rule() {
    Rule::IfStatement => {
      let mut stmt = npair.into_inner();
      let condition = build_ast_from_boolean_expr(stmt.next().unwrap().into_inner(), ps);
      let (body, elsc) = build_ast_from_if_body(stmt, ps);
      return Statement::If(condition, body, elsc);
    }
    Rule::WhileLoop => {
      let mut stmt = npair.into_inner();
      let condition = build_ast_from_boolean_expr(stmt.next().unwrap().into_inner(), ps);
      let body = build_ast_from_body(stmt, ps);
      return Statement::While(condition, body);
    }
    Rule::ForLoop => {
      let lp = npair.into_inner().next().unwrap();
      match lp.as_rule() {
        Rule::ForLoopInt => {
          let mut stmt = lp.into_inner();
          let name = get_next_symbol!(stmt);
          let from = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
          let to = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
          let body = build_ast_from_body(stmt, ps);
          return Statement::ForInt(name, from, to, body);
        }
        Rule::ForLoopArray => {
          let mut stmt = lp.into_inner();
          let name = get_next_symbol!(stmt);
          let array = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
          let body = build_ast_from_body(stmt, ps);
          return Statement::ForArray(name, array, body);
        }
        _ => unreachable!()
      }
    }
    Rule::LetStatement => {
      let mut stmt = npair.into_inner();
      let single_or_multiple = stmt.next().unwrap();
      if single_or_multiple.as_rule() == Rule::LetSingle {
        let mut sing = single_or_multiple.into_inner();
        let name = build_ast_from_typed_ident(sing.next().unwrap().into_inner(), ps);
        let size;
        if !sing.is_empty() {
          let size_pair = sing.next().unwrap();
          let w = size_pair.into_inner().next().unwrap().into_inner();
          size = match build_ast_from_word(w) {
            Word::Unsigned(n) => Some(n),
            Word::Signed(n) if n > 0 => Some(n as u32),
            _ => panic!("invalid array size")
          };
        } else {
          size = None;
        }
        let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
        if let Some(body_pair) = stmt.next() {
          let body = build_ast_from_body(body_pair.into_inner(), ps);
          if let Some(s) = size {
            return Statement::LetBlockArray(name, value, s, body);
          } else {
            return Statement::LetBlock(name, value, body);
          }
        } else {
          if let Some(s) = size {
            return Statement::LetArray(name, value, s);
          } else {
            return Statement::Let(name, value);
          }
        }
      } else {
        let mult = single_or_multiple.into_inner();
        let mut names = Vec::new();
        for tident in mult {
          names.push(build_ast_from_typed_ident(tident.into_inner(), ps));
        }
        let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
        if let Some(body_pair) = stmt.next() {
          let body = build_ast_from_body(body_pair.into_inner(), ps);
          return Statement::LetMultiBlock(names, value, body);
        } else {
          return Statement::LetMulti(names, value);
        }
      }
    }

    rule @ (Rule::Assignment | Rule::DerefAssignment) => {
      let mut stmt = npair.into_inner();
      if rule == Rule::DerefAssignment {
        stmt = stmt.next().unwrap().into_inner();
      }
      let mut lvalue = build_ast_from_lvalue(stmt.next().unwrap().into_inner(), ps);
      let assigntype = stmt.next().unwrap();
      if assigntype.as_rule() == Rule::SingleAssignment {
        stmt = assigntype.into_inner();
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
        let value = build_ast_from_expr(stmt.next().unwrap().into_inner(), ps);
        if let LValue::Index(name, index) = lvalue {
          if rule == Rule::DerefAssignment {
            return Statement::DerefArrayAssignment(*name, index, op, value);
          } else {
            return Statement::ArrayAssignment(*name, index, op, value);
          }
        } else {
          if rule == Rule::DerefAssignment {
            return Statement::ArrayAssignment(lvalue, Expr::Word(Word::Unsigned(0)), op, value);
          } else {
            return Statement::Assignment(lvalue, op, value);
          }
        }
      } else {
        let mut assigns = Vec::new();
        if let LValue::Index(name, index) = lvalue {
          assigns.push(Statement::ArrayAssignment(*name, index, AssignmentOperator::Eq, Expr::Ret(0)));
        } else {
          assigns.push(Statement::Assignment(lvalue, AssignmentOperator::Eq, Expr::Ret(0)));
        }
        let mut r = 1;
        stmt = assigntype.into_inner();
        let mut next_pair = stmt.next().unwrap(); 
        while !stmt.is_empty() {
          let n = build_ast_from_lvalue(next_pair.into_inner(), ps);
          next_pair = stmt.next().unwrap(); 
          if let LValue::Index(name, index) = n {
            assigns.push(Statement::ArrayAssignment(*name, index, AssignmentOperator::Eq, Expr::Ret(r)));
          } else {
            assigns.push(Statement::Assignment(n, AssignmentOperator::Eq, Expr::Ret(r)));
          }
          r += 1;
        }
        let fcall = build_ast_from_statement(Pairs::single(next_pair), ps);
        if let Statement::Call(_,_) = fcall {
          assigns.insert(0, fcall);
          return Statement::Block(assigns);
        } else {
          panic!("multiple assignments requires function call");
        }
      }
    }

    Rule::Return => {
      let mut stmt = npair.into_inner();
      let mut values = Vec::new();
      while let Some(value) = stmt.next() {
        values.push(build_ast_from_expr(value.into_inner(), ps));
      }
      return Statement::Return(values);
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

    Rule::Expr => {
      let k = npair.as_str().to_string();
      let mut expr = npair.into_inner();
      let base = build_ast_from_expr(expr, ps);
      match base {
        Expr::Call(name, args) => {
          return Statement::Call(*name, args);
        }
        a => panic!("unsupported expression at statement position: {:?}", k)
      }
    }

    Rule::SystemCall => {
      let mut stmt = npair.into_inner();
      let name = stmt.next().unwrap();
      let sname = match name.as_str() {
        "break" => SystemFunction::Break,
        "free" => SystemFunction::Free,
        "print" => SystemFunction::Print,
        "println" => SystemFunction::PrintLn,
        "fastcopy" => SystemFunction::FastCopy,
        "sleep" => SystemFunction::Sleep,
        "sleep:frame" => SystemFunction::SleepFrame,
        "window:new" => SystemFunction::WindowNew,
        "window:close" => SystemFunction::WindowClose,
        "image:load" => SystemFunction::ImageLoad,
        "image:include" => SystemFunction::ImageInclude,
        "image:clear" => SystemFunction::ImageClear,
        "image:show" => SystemFunction::ImageShow,
        "sound:include" => SystemFunction::SoundInclude,
        "sound:play" => SystemFunction::SoundPlay,
        "sound:resume" => SystemFunction::SoundResume,
        "sound:resume:queue" => SystemFunction::SoundResumeQueue,
        "sound:pause" => SystemFunction::SoundPause,
        "sound:stop" => SystemFunction::SoundStop,
        "sound:wait" => SystemFunction::SoundWait,
        "exit" => SystemFunction::Exit,
        n => panic!("invalid system function name: @{}", n)
      };
      if sname == SystemFunction::SoundInclude {
        let name = get_symbol(stmt.next().unwrap().as_str().to_string(), ps);
        let path = build_ast_from_string(stmt.next().unwrap().into_inner().next().unwrap().into_inner());

        let mut bytes = vec![];
        let mut file = File::open(Path::join(&ps.current_path, &PathBuf::from(&path))).unwrap();
        file.read_to_end(&mut bytes);
        ps.sounds.push((bytes, name));
        return Statement::System(sname, Vec::new());

      } else if sname == SystemFunction::ImageInclude {
        let name = get_symbol(stmt.next().unwrap().as_str().to_string(), ps);
        let path = build_ast_from_string(stmt.next().unwrap().into_inner().next().unwrap().into_inner());

        let mut data = Vec::new();
        let mut bytes = Vec::new();
        let mut file = File::open(Path::join(&ps.current_path, &PathBuf::from(&path))).unwrap();
        file.read_to_end(&mut bytes);
 
        #[cfg(feature = "graphics")]
        {
          let img = image::load_from_memory(&bytes).unwrap();
          let img_rgba = img.to_rgba8();
          data.push(img_rgba.width() as u32);
          data.push(img_rgba.height() as u32);
 
          for rgba in img_rgba.pixels() {
            let [r,g,b,a] = rgba.channels() else { panic!() };
            data.push((*r as u32) | ((*g as u32) << 8) | ((*b as u32) << 16) | ((*a as u32) << 24));
          }
        }

        ps.images.push((data, name));
        return Statement::System(sname, Vec::new());

      } else {
        let mut args = Vec::new();
        while let Some(arg) = stmt.next() {
          args.push(build_ast_from_expr(arg.into_inner(), ps));
        }
        return Statement::System(sname, args);
      }
    }

    Rule::FunctionDefinition => {
      let mut xs = npair.into_inner();
      let name = get_symbol(xs.next().unwrap().as_str().to_string(), ps);
      let mut args = Vec::new();
      let mut body = Vec::new();
      while let Some(npair) = xs.next() {
        match npair.as_rule() {
          Rule::Params => {
            let mut npairs = npair.into_inner();
            args = parse_params(npairs, ps);
          }
          Rule::Statement => {
            body.push(build_ast_from_statement(npair.into_inner(), ps));
          }
          Rule::EOI => {}
          Rule::COMMENT => {}
          _ => unreachable!()
        }
      }
      let fname = get_symbol(format!("#closure:{}", ps.closures.len()), ps);
      let fselv = get_symbol(format!("#self:closure:{}", ps.closures.len()), ps);
      ps.closures.insert(fname, parse_long_closure(fname, fselv, args, body));
      return Statement::Let(TypedSymbol(Type::Reg(GlobalType::Closure(fname,1)), name), Expr::Closure(fname));
    }

    Rule::Block => {
      let mut stmt = npair.into_inner();
      let body = build_ast_from_body(stmt, ps);
      return Statement::If(BooleanExpr::Literal(true), body, vec![]);
    }

    _ => unreachable!()
  }
}

fn build_ast_from_expr(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> Expr {
  let expair = pairs.next().unwrap();
  match expair.as_rule() {
    Rule::Expr => {
      return build_ast_from_expr(expair.into_inner(), ps);
    }
    Rule::String => {
      let sym = get_symbol(format!("#string:{}", ps.string_literals.len()), ps);
      ps.string_literals.push((build_ast_from_string(expair.into_inner()), sym));
      return Expr::Loc(SymLoc(sym, GlobalType::String(0), 0));
    }
    Rule::LValue => {
      let name = build_ast_from_lvalue(expair.into_inner(), ps);
      if let Some(ex) = ps.define_map.get(&name.clone().sym().0) {
        return ex.clone();
      } else if let LValue::Sym(sym) = name {
        return Expr::Loc(SymLoc(sym, GlobalType::Unknown, 0));
      } else if let LValue::Index(ll,index) = name {
        return Expr::Index(Box::new(Expr::LValue(ll)), Box::new(index));
      } else {
        return Expr::LValue(Box::new(name));
      }
    }
    Rule::RefExpr => {
      let mut refr = expair.into_inner();
      let name = build_ast_from_lvalue(refr.next().unwrap().into_inner(), ps);
      if let LValue::Index(ll, index) = name {
        return Expr::RefIndex(ll, Box::new(index));
      } else {
        return Expr::Reference(Box::new(name));
      }
    }
    Rule::Term => {
      let mut expr = expair.into_inner();
      return build_ast_from_term(expr, ps);
    }
    Rule::StartsWithTerm => {
      let mut expr = expair.into_inner();
      let lhs = build_ast_from_term(expr.next().unwrap().into_inner(), ps);
      if !expr.is_empty() {
        let continued = expr.next().unwrap();
        if continued.as_rule() == Rule::BinaryExpr {
          let mut bin = continued.into_inner();
          let bop = bin.next().unwrap();
          let mut rhs = build_ast_from_term(bin.next().unwrap().into_inner(), ps);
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
            "." => BinaryOperator::Dot,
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
          while !bin.is_empty() {
            let r_rhs = build_ast_from_term(bin.next().unwrap().into_inner(), ps);
            rhs = Expr::Binary(Box::new(rhs), op, Box::new(r_rhs));
          }
          return Expr::Binary(Box::new(lhs), op, Box::new(rhs));
        } else {
          let mut inx = continued.into_inner();
          let val = build_ast_from_term(inx.next().unwrap().into_inner(), ps);
          return Expr::Index(Box::new(lhs), Box::new(val));
        }
      } else {
        return lhs;
      }
    }
    Rule::UnaryExpr => {
      let mut expr = expair.into_inner();
      let bop = expr.next().unwrap();
      let rhs = build_ast_from_term(expr.next().unwrap().into_inner(), ps);
      let op = match bop.as_str() {
        "-" => UnaryOperator::Neg,
        "!" => UnaryOperator::Not,
        "~" => UnaryOperator::BNot,
         _ => unreachable!()
      };
      return Expr::Unary(op, Box::new(rhs));
    }
    Rule::BooleanExpr => {
      let boolean = build_ast_from_boolean_expr(expair.into_inner(), ps);
      return Expr::Boolean(boolean);
    }
    Rule::Deref => {
      let mut refr = expair.into_inner();
      let name = build_ast_from_lvalue(refr.next().unwrap().into_inner(), ps);
      if let LValue::Index(ll, index) = name {
        let a = Expr::Index(Box::new(Expr::LValue(ll)), Box::new(index));
        return Expr::Index(Box::new(a), Box::new(Expr::Word(Word::Unsigned(0))));
      } else {
        return Expr::Index(Box::new(Expr::LValue(Box::new(name))), Box::new(Expr::Word(Word::Unsigned(0))));
      }
    }
    Rule::ArrayExpr => {
      let mut array = Vec::new();
      let short_or_long = expair.into_inner().next().unwrap();
      if short_or_long.as_rule() == Rule::ShortArrayExpr {
        let mut elements = short_or_long.into_inner();
        let expr = build_ast_from_expr(elements.next().unwrap().into_inner(), ps);
        let size = build_ast_from_word(elements.next().unwrap().into_inner());
        let s = match size {
          Word::Unsigned(n) if n > 0 => n,
          Word::Signed(n) if n > 0 => n as u32,
          _ => panic!("invalid size for short-form array")
        };
        for i in 0..s {
          array.push(expr.clone());
        }
      } else {
        let elements = short_or_long.into_inner();
        for element in elements {
          array.push(build_ast_from_expr(element.into_inner(), ps));
        }
      }
      return Expr::Array(array);
    }
    r => panic!("{:?}", r)
  }
}

fn build_ast_from_term(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> Expr {
  let expair = pairs.next().unwrap();
  let term0 = build_ast_from_term0(expair, ps);
  let mut term;
  if let Expr::LValue(lvalue) = term0 {
    if let LValue::Sym(sym) = *lvalue {
      if let Some(ex) = ps.define_map.get(&sym.0) {
        term = ex.clone();
      } else {
        term = Expr::Loc(SymLoc(sym, GlobalType::Unknown, 0));
      }
    } else {
      term = Expr::LValue(lvalue);
    }
  } else {
    term = term0;
  }
  while !pairs.is_empty() {
    let mut func = pairs.next().unwrap().into_inner();
    let mut args = Vec::new();
    while let Some(arg) = func.next() {
      args.push(build_ast_from_expr(arg.into_inner(), ps));
    }
    term = Expr::Call(Box::new(term), args);
  }
  return term;
}
  
fn build_ast_from_term0(mut expair: Pair<Rule>, ps: &mut ParseState) -> Expr {
  match expair.as_rule() {
    Rule::LValue => {
      let mut npair = expair.into_inner();
      return Expr::LValue(Box::new(build_ast_from_lvalue(npair, ps)));
    }
    Rule::Word => {
      let word = build_ast_from_word(expair.into_inner());
      return Expr::Word(word);
    }
    Rule::Expr => {
      return build_ast_from_expr(expair.into_inner(), ps);
    }
    Rule::StartsWithTerm => {
      return build_ast_from_expr(Pairs::single(expair), ps);
    }
    Rule::Deref => {
      let expr = build_ast_from_expr(expair.into_inner(), ps);
      return Expr::Index(Box::new(expr), Box::new(Expr::Word(Word::Unsigned(0))));
    }
    Rule::Malloc => {
      let size = build_ast_from_expr(expair.into_inner().next().unwrap().into_inner(), ps);
      return Expr::Malloc(Box::new(size));
    }
    Rule::SizeOf => {
      let gtype = parse_type(expair.into_inner().as_str(), ps);
      return Expr::SizeOf(gtype);
    }
    Rule::NArgs => {
      let sym = get_symbol(String::from("@nargs"), ps);
      return Expr::Loc(SymLoc(sym, GlobalType::Word(0),  0));
    }
    Rule::Closure => {
      let mut params = Vec::new();
      let mut inner = expair.into_inner();
      let mut pair = inner.next().unwrap();
      if pair.as_rule() == Rule::Params {
        params = parse_params(pair.into_inner(), ps);
        pair = inner.next().unwrap();
      }
      let expr = build_ast_from_expr(pair.into_inner(), ps);
      let name = get_symbol(format!("#closure:{}", ps.closures.len()), ps);
      let selv = get_symbol(format!("#self:closure:{}", ps.closures.len()), ps);
      ps.closures.insert(name, parse_closure(name, selv, params, expr));
      return Expr::Closure(name);
    }
    _ => panic!("{:?}", expair.as_rule()) //unreachable!()
  }
}

fn build_ast_from_typed_ident(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> TypedSymbol {
  let mut ntyp = pairs.next().unwrap().into_inner();
  let name = pairs.next().unwrap();

  let sym = get_symbol(name.as_str().to_string(), ps);

  let typ;
  if ntyp.is_empty() {
    typ = Type::Stack(GlobalType::Unknown);
  } else {
    let a = ntyp.next().unwrap();
    if a.as_rule() == Rule::TypeBase {
      ntyp = a.into_inner();
      if ntyp.is_empty() {
        typ = Type::Stack(GlobalType::Unknown);
      } else {
        let w = ntyp.next().unwrap();
        let r;

        let alloctype;
        let allowptr;
        if w.as_rule() == Rule::TypeAlloc {
          alloctype = match w.as_str() {
            "reg" => |gt| Type::Reg(gt),
            "stw" => |gt| Type::Stack(gt),
            "stb" => |gt| Type::Stack(GlobalType::Byte(0)),
            _ => unreachable!()
          };
          allowptr = w.as_str() != "stb";
          r = ntyp.next();
        } else {
          alloctype = |gt| Type::Stack(gt);
          allowptr = true;
          r = Some(w);
        }

        let reftype;
        if allowptr && let Some(rf) = r {
          reftype = parse_type(rf.as_str(), ps);
        } else {
          reftype = GlobalType::Unknown;
        }
        typ = alloctype(reftype);
      }
    } else {
      let styp = a.as_str().strip_prefix("st:").unwrap();
      let rtyp = styp.trim_start_matches("&");
      let rcnt = styp.len() - rtyp.len();
      let tsym = get_symbol(String::from(rtyp), ps);
      typ = Type::Stack(GlobalType::Struct(tsym, rcnt));
    }
  }
  return TypedSymbol(typ, sym);
}

fn build_ast_from_boolean_expr(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> BooleanExpr {
  let expair = pairs.next().unwrap();
  match expair.as_rule() {
    Rule::Identifier => {
      let name = get_symbol(expair.as_str().to_string(), ps);
      return BooleanExpr::Loc(SymLoc(name,GlobalType::Unknown,0));
    }
    Rule::BooleanLiteral => {
      let lit = expair.as_str() == "true";
      return BooleanExpr::Literal(lit);
    }
    Rule::AtomicBooleanExpr => {
      return build_ast_from_boolean_expr(expair.into_inner(), ps);
    }
    Rule::BooleanExpr => {
      return build_ast_from_boolean_expr(expair.into_inner(), ps);
    }
    Rule::BinaryBooleanExpr => {
      let mut expr = expair.into_inner();
      let mut lhs = build_ast_from_term(expr.next().unwrap().into_inner(), ps);
      let bop = expr.next().unwrap();
      let mut rhs = build_ast_from_term(expr.next().unwrap().into_inner(), ps);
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
      let lhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), ps);
      let bop = expr.next().unwrap();
      let rhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), ps);
      let op = match bop.as_str() {
        "||" => BooleanChainOperator::Or,
        "&&" => BooleanChainOperator::And,
         _ => unreachable!()
      };
      return BooleanExpr::Chain(Box::new(lhs), op, Box::new(rhs));
    }
    Rule::UnaryBooleanExpr => {
      let mut expr = expair.into_inner();
      let rhs = build_ast_from_boolean_expr(expr.next().unwrap().into_inner(), ps);
      return BooleanExpr::Not(Box::new(rhs));
    }
    _ => unreachable!()
  }
}

fn build_ast_from_if_body(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> (Vec<Statement>, Vec<Statement>) {
  let mut body = Vec::new();
  let mut elsc = Vec::new();
  for pair in pairs {
    if pair.as_rule() == Rule::ElseIfClause {
      let mut elseif = pair.into_inner();
      let cond = build_ast_from_boolean_expr(elseif.next().unwrap().into_inner(), ps);
      let (sbody, selsc) = build_ast_from_if_body(elseif, ps);
      elsc = vec![Statement::If(cond, sbody, selsc)];
      break;

    } else if pair.as_rule() == Rule::ElseClause {
      elsc = build_ast_from_body(pair.into_inner(), ps);
      break;

    } else {
      body.push(build_ast_from_statement(pair.into_inner(), ps));
    }
  }
  return (body, elsc);
}

fn build_ast_from_body(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> Vec<Statement> {
  let mut body = Vec::new();
  for pair in pairs {
    body.push(build_ast_from_statement(pair.into_inner(), ps));
  }
  return body;
}

fn build_ast_from_lvalue(mut pairs: Pairs<Rule>, ps: &mut ParseState) -> LValue {
  let first_pair = pairs.next().unwrap();
  let mut left;
  if first_pair.as_rule() == Rule::Identifier {
    let name = get_symbol(String::from(first_pair.as_str()), ps);
    left = LValue::Sym(name);
  } else {
    let sub = first_pair.into_inner().next().unwrap().into_inner();
    let slv = build_ast_from_lvalue(sub, ps);
    left = LValue::Index(Box::new(slv), Expr::Word(Word::Unsigned(0)));
  }
  if pairs.is_empty() {
    return left;
  }
  let next = pairs.next().unwrap();
  let index;
  let dot;
  if next.as_rule() == Rule::Expr {
    index = Some(build_ast_from_expr(next.into_inner(), ps));
    dot = pairs.next();
  } else {
    index = None;
    dot = Some(next);
  }

  if let Some(index_v) = index {
    left = LValue::Index(Box::new(left), index_v);
  }

  if let Some(dot_pair) = dot {
    let mut lvalue = left;
    let mut dot_v = build_ast_from_lvalue(dot_pair.into_inner(), ps);
    return shift_lvalue_recursion(lvalue, dot_v);
  } else {
    return left;
  }
}

fn shift_lvalue_recursion(left: LValue, right: LValue) -> LValue {
  match right {
    LValue::Dot(ll, lf) => {
      return LValue::Dot(Box::new(shift_lvalue_recursion(left, *ll)), lf);
    }
    LValue::Index(ll, ix) => {
      return LValue::Index(Box::new(shift_lvalue_recursion(left, *ll)), ix);
    }
    LValue::Sym(ll) => {
      return LValue::Dot(Box::new(left), ll);
    }
  }
}

fn parse_type(type_str: &str, ps: &mut ParseState) -> GlobalType {
  let without_ref = type_str.trim_start_matches("&");
  let refcount = type_str.len() - without_ref.len();
  let gtype = match without_ref {
    "word" => GlobalType::Word(refcount),
    "byte" => GlobalType::Byte(refcount),
    "string" => GlobalType::String(refcount),
    "function" => GlobalType::Function(Symbol(0), if refcount == 0 {1} else {refcount}),
    "closure" => GlobalType::Closure(Symbol(0), refcount),
    typ => GlobalType::Struct(get_symbol(String::from(typ), ps), refcount),
  };
  return gtype;
}

fn parse_params(mut npairs: Pairs<Rule>, ps: &mut ParseState) -> Vec<TypedSymbol> {
  let mut args = Vec::new();
  while let Some(ident) = npairs.next() {
    if ident.as_rule() == Rule::Identifier {
      args.push(TypedSymbol(Type::Reg(GlobalType::Word(0)), get_symbol(ident.as_str().to_string(), ps)));
    } else if ident.as_str() == "string" {
      args.push(TypedSymbol(Type::Reg(GlobalType::String(0)), get_symbol(npairs.next().unwrap().as_str().to_string(), ps)));
    } else {
      let mut refi = ident.into_inner();
      let refcount = refi.next().unwrap().as_str().len();
      let reftype = match refi.next().unwrap().as_str() {
        "w" | "word" => GlobalType::Word(refcount),
        "b" | "byte" => GlobalType::Byte(refcount),
        "s" | "string" => GlobalType::String(refcount),
        "f" | "function" => GlobalType::Function(Symbol(0), refcount),
        "closure" => GlobalType::Closure(Symbol(0), refcount),
        st => {
          let stname = get_symbol(String::from(st), ps);
          GlobalType::Struct(stname, refcount)
        }
      };
      args.push(TypedSymbol(Type::Reg(reftype), get_symbol(npairs.next().unwrap().as_str().to_string(), ps)));
    }
  }
  return args;
}
