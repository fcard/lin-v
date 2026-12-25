use crate::ast::*;
use std::collections::{HashMap, HashSet};

pub fn find_struct_sizes(top: &mut Top) {
  let mut sizes = HashMap::new();
  for name in top.structs.clone().keys() {
    let mut marked = HashSet::new();
    find_struct_size_single(top, &name, marked, &mut sizes);
    let def = top.structs.get_mut(&name).unwrap();
    let mut offset = 0;
    for field in def.field_order.clone() {
      let f = def.fields.get_mut(&field).unwrap();
      let s = match f.gtype {
        GlobalType::Word(_) => 4,
        GlobalType::Byte(0) => 1,
        GlobalType::Byte(_) => 4,
        GlobalType::String(_) => 4,
        GlobalType::Struct(stname,0) => sizes.get(&stname).cloned().unwrap(),
        GlobalType::Struct(_,_) => 4,
        GlobalType::Closure(_,0) => 8,
        GlobalType::Closure(_,_) => 4,
        GlobalType::Function(_,0) => panic!("function has no size"),
        GlobalType::Function(_,_) => 4,
        GlobalType::Unknown => unreachable!(),
      };
      if s != 1 && offset % 4 != 0 {
        offset += 4 - (offset % 4);
      }
      f.offset = offset;
      offset += s as i16;
    }
  }
  for (name, size) in sizes {
    let s = top.structs.get_mut(&name).unwrap();
    s.size = size;
  }
}

fn find_struct_size_single(top: &Top, name: &Symbol, mut m: HashSet<Symbol>, sz: &mut HashMap<Symbol,usize>) {
  m.insert(*name);
  let def = top.structs.get(name).unwrap();
  if sz.get(name).cloned().unwrap_or(0) == 0 {
    let mut size = 0;
    for field in def.fields.keys().cloned() {
      let s;
      match def.fields.get(&field).unwrap().gtype {
        GlobalType::Byte(0) => { s = 1; }
        GlobalType::Byte(_) => { s = 4; }
        GlobalType::Word(_) => { s = 4; }
        GlobalType::String(_) => { s = 4; }
        GlobalType::Struct(sname, 0) => {
          if m.contains(&sname) {
            panic!("cycle found in struct");
          }
          find_struct_size_single(top, &sname, m.clone(), sz);
          s = sz.get(&sname).cloned().unwrap();
        }
        GlobalType::Struct(sname, _) => { s = 4; }
        GlobalType::Closure(_,0) => { s = 8; }
        GlobalType::Closure(_,_) => { s = 4; }
        GlobalType::Function(_,0) => panic!("function has no size"),
        GlobalType::Function(_,_) => { s = 4; }
        GlobalType::Unknown => unreachable!(),
      }
      if s != 1 && size % 4 != 0 {
        size += 4 - (size % 4);
      }
      size += s;
    }
    if size != 1 && size % 4 != 0 {
      size = size + (4 - (size % 4));
    }
    sz.insert(*name, size);
  }
}
