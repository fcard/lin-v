cargo run -- "$1" 2>/dev/null >target/out.asm
java -jar rars1_6.jar target/out.asm | tail -n +3
