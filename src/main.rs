mod parser;
mod ast;
mod machine_ast;
mod simplify;
mod saved;
mod compile;

fn main() {
  let src = "
    function f(x,y)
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
  ";

  let (data, text) = compile::lower(src);
  for t in text {
    println!("{:?}", t);
  }
}
