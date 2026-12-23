for file in examples/*; do
  if [ "$(head -n 1 "$file")" != "#notest" ]; then
    cargo run -- "$file" > target/out.asm
    java -jar rars1_6.jar target/out.asm | tail -n +3 > target/asm.out
    diff -s "${file//examples/examples_output}.out" target/asm.out
  fi
done
