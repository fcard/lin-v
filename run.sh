#!/bin/bash
./target/debug/lin-v "$1" -o target/out.asm 2>/dev/null 
java -jar rars1_6.jar target/out.asm | tail -n +3
