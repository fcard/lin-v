# LIN-V

A compiler for the **lin-v** language to RISC-V assembly that is runnable on the RARS simulator.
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
```
$ ./target/release/lin-v <INPUT-FILES> -o <OUTPUT-FILE>
$ ./target/release/lin-v <INPUT-FILES> # to output to stdout
```
Alternatively, run the project directly with
```
$ cargo run --release -- <INPUT-FILES> -o <OUTPUT-FILE>
$ cargo run --release -- <INPUT-FILES>
```

Use the [RARS simulator](https://github.com/TheThirdOne/rars) to assemble and run the code.
```
$ ./target/release/lin-v input.lv -o output.asm
$ java -jar rars1_6.jar output.asm
```
Alternatively, copy the contents of the output file into the RARS GUI and execute it there.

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

* Make own assembler and maybe even simulator to no longer depend on RARS
* Support for other targets
