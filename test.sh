#!/bin/bash
cargo build || exit 1
for file in examples/*.lv; do
  if [ "$(head -n 1 "$file")" != "#notest" ]; then
    echo "Testing: $file"
    if [ "$(head -n 1 "$file")" != "#error" ]; then
      ./target/debug/lin-v --nargs "$file" -o target/out.asm
      java -jar rars1_6.jar target/out.asm | tail -n +3 > target/asm.out
      ./target/debug/lin-v --nargs -i "$file" > target/interpreter.out
    else
      ./target/debug/lin-v --nargs "$file" 2>&1 | grep -A1 'panicked at' | tail -n 1 > target/asm.out
      ./target/debug/lin-v --nargs -i "$file" 2>&1 | grep -A1 'panicked at' | tail -n 1 > target/interpreter.out
    fi
    diff -s "${file//examples/examples_output}.out" target/asm.out
    diff -s "${file//examples/examples_output}.out" target/interpreter.out
  fi
done
