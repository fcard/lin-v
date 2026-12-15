mod parser;
mod ast;
mod machine_ast;
mod simplify;

fn main() {
  let src = "
    function f(x,y)
      label k
      let reg a = x + y
      if (x < y) && (y < z)
        return a * 2
      end
    end
    global word K = -10
    global byte B = -127
    function p
    end
  ";

  let (ast, symbol_map) = parser::parse(src).unwrap();
  let sast = simplify::simplify(ast, symbol_map.len());
  println!("{:?}", sast);
}
