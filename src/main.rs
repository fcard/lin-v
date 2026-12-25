#![allow(unused)]
#![allow(non_snake_case)]

use std::env;
use std::fs::*;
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let src = "
    function main(x,y)
      label k
      let reg a = x * 2
      if (x < 1) && (y < 2)
        return a / 2
      end
      p(a)
      return a
    end
    global word K = -10
    global byte B = -127
    function p(u)
      return u * 3;
    end

    function factorial(n)
      let reg result = 1
      for i from 1 to n
        result *= i
      end
      return result
    end

    function factorial:rec(n)
      if n <= 1
        return 1
      end
      return n * factorial:rec(n-1)
    end
  ";

  let args: Vec<String> = env::args().skip(1).collect();
  if args.is_empty() {
    println!("{}", compile::compile(src, "."));
  } else {
    let mut i = 0;
    let mut result = Vec::new();
    let mut output_to_file = false;
    while i < args.len() {
      if args[i]== "-o" {
        i += 1;
        output_to_file = true;
        break;
      } else {
        if let Ok(string) = read_to_string(&args[i]) {
          result.push(compile::compile(&string, &args[i]));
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
  return Ok(());
}
