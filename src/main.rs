#![allow(unused)]
#![allow(non_snake_case)]
#![allow(arithmetic_overflow)]

use std::env;
use std::fs::*;
use std::collections::HashMap;
mod parser;
mod closures;
mod ast;
mod machine_ast;
mod consts;
mod struct_size;
mod simplify;
mod saved;
mod scope;
mod compile;
mod return_type;
mod type_inference;
mod check_undefined;
mod optimize;
mod interpreter;

#[cfg(feature = "graphics")]
mod graphics;

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let args: Vec<String> = env::args().skip(1).collect();
  if args.is_empty() {
    println!("lin-v <INPUTS> -o <OUTPUT> # compile to file");
    println!("lin-v -i <INPUT> # run file via interpreter");
  } else {
    let mut stdlib = HashMap::new();
    stdlib.insert(String::from("graphics.lv"), String::from(include_str!("../std/graphics.lv")));
    stdlib.insert(String::from("key.lv"), String::from(include_str!("../std/key.lv")));
    stdlib.insert(String::from("math.lv"), String::from(include_str!("../std/math.lv")));
     
    let mut i = 0;
    let mut result = Vec::new();
    let mut output_to_file = false;
    let mut interpret = false;
    if args[0] == "-i" {
      if args.len() != 2 {
        todo!();
      } else {
        if let Ok(string) = read_to_string(&args[1]) {
          let (data, mut text, main) = compile::lower(&string, &args[1], &stdlib);
          let mut ftext = vec![
            machine_ast::Instruction::JAL(machine_ast::Register::RA, main),
            machine_ast::Instruction::AddI(machine_ast::Register::A7, machine_ast::Register::Zero, 10),
            machine_ast::Instruction::ECall
          ];
          ftext.append(&mut text);
          interpreter::interpret(ftext, data);
        }
      }
    } else {
      while i < args.len() {
        if args[i]== "-o" {
          i += 1;
          output_to_file = true;
          break;
        } else if args[i]== "-i" {
          interpret = true;
        } else {
          if let Ok(string) = read_to_string(&args[i]) {
            result.push(compile::compile(&string, &args[i], &stdlib));
          } else {
            panic!("Could not read file: {}", &args[i]);
          }
          i += 1;
        }
      }
      if output_to_file {
        if i < args.len() {
          write(&args[i], result.join("\n"))?;
        } else {
          panic!("missing output file");
        }
      } else {
        println!("{}", result.join("\n"));
      }
    }
  }
  return Ok(());
}
