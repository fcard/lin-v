# LIN-V

A compiler and interpreter for the **lin-v** language. Compiles to RISC-V assembly that is runnable on the RARS simulator, but it can also independently run code.
For educational purposes mainly.

## Example Code

```
function main
  let variable = 10 + 20
  let func = |x| x + 1
  @println(func(variable))

  let a = 1
  let b = 2
  a, b = another_function(a,b)
  @println(a)
  @println(b)

  let x = 1 in
    variable = 2 * x
  end
  @println(variable)
end

function another_function(x,y)
  return x+y, x-y
end
```

The `examples` directory has many more snippets, which are also used for testing.

## Building & Running

Install Rust and Cargo, and build a executable like so:
```
$ cargo build --release
```
It will be generated in the directory `target/release`
Run it like so:
```sh
$ ./target/release/lin-v <INPUT-FILES> -o <OUTPUT-FILE>
$ ./target/release/lin-v <INPUT-FILES> -o <OUTPUT-FILE>
$ ./target/release/lin-v -i <INPUT-FILE> # to run the code using the built-in interpreter
```
Alternatively, run the project directly with
```sh
$ cargo run --release -- <INPUT-FILES> -o <OUTPUT-FILE>
$ cargo run --release -- <INPUT-FILES>
$ cargo run --release -- -i <INPUT-FILE>
```

The code is also compatible with the [RARS simulator](https://github.com/TheThirdOne/rars).
```
$ ./target/release/lin-v input.lv -o output.asm
$ java -jar rars1_6.jar output.asm
```

## Features

* simple syntax
* register variables (`let reg x = 1`)
* multiple return values
* closures
* relaxed static type system
* type inference

## TODO

* floating point numbers
* intrinsic char type and better string support
* basic standard library
* proper error reporting

# Long-Term Goals

* Add more features to the interpreter to match RARS/MARS
* Support for other targets
