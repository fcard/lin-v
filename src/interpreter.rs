use crate::machine_ast::*;
use crate::ast::Symbol;
use std::collections::{HashMap, BinaryHeap};
use std::time::{Duration, Instant};
use std::thread::{self, sleep};
use std::io::{BufRead, BufReader, Cursor};

#[cfg(feature = "sound")]
use rodio::{Decoder, MixerDeviceSink, Player, source::{SineWave, Source}};

#[cfg(feature = "graphics")]
use pollster::FutureExt;


#[cfg(feature = "graphics")]
use std::sync::{Arc, Mutex, mpsc::{channel, Sender, Receiver}};

#[cfg(feature = "graphics")]
type SenderP = Sender<(u32, u32, u32, Arc<Mutex<Vec<i32>>>)>;

#[cfg(not(feature = "graphics"))]
type SenderP = ();

#[cfg(feature = "graphics")]
type ReceiverQ = Receiver<bool>;

#[cfg(not(feature = "graphics"))]
type ReceiverQ = ();

#[cfg(not(feature = "graphics"))]
use std::sync::mpsc::{channel, Sender, Receiver};

#[cfg(feature = "graphics")]
use std::pin::Pin;

#[cfg(feature = "graphics")]
use std::future::Future;

#[cfg(feature = "graphics")]
use crate::graphics::*;

struct LabelMap {
  addresses: HashMap<Symbol, usize>,
  names: HashMap<Symbol, String>,
}

impl std::ops::Index<&Symbol> for LabelMap {
  type Output = usize;

  fn index(&self, index: &Symbol) -> &Self::Output {
    #[cfg(feature = "debug_extra")]
    return self.addresses.get(index).expect(&format!("undefined label: {}", self.names.get(index).unwrap_or(&format!("%{}", index.0))));

    #[cfg(not(feature = "debug_extra"))]
    return self.addresses[index];
  }
}

impl LabelMap {
  fn new(names: HashMap<Symbol, String>) -> Self {
    LabelMap { names, addresses: HashMap::new() }
  }

  fn insert(&mut self, sym: Symbol, addr: usize) {
    self.addresses.insert(sym, addr);
  }
}

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
struct HeapElement {
  address: i32,
  size: i32,
}

impl PartialOrd for HeapElement {
  fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
    return self.size.partial_cmp(&other.size);
  }
}

impl Ord for HeapElement {
  fn cmp(&self, other: &Self) -> std::cmp::Ordering {
    return self.size.cmp(&other.size);
  }
}

impl HeapElement {
  fn new(address: i32, size: i32) -> Self {
    HeapElement { address, size }
  }

  fn split(self, size: i32) -> (Self, Self) {
    let p = HeapElement::new(self.address + size, self.size - size);
    let q = HeapElement::new(self.address, size);
    return (p, q);
  }
}

#[derive(Debug,Clone)]
struct HeapManager {
  free_blocks: BinaryHeap<HeapElement>,
  used_blocks: HashMap<i32, i32>,
}

impl HeapManager {
  fn new(address: i32, size: i32) -> Self {
    let mut free_blocks = BinaryHeap::new();
    free_blocks.push(HeapElement::new(address, size));

    HeapManager {
      free_blocks,
      used_blocks: HashMap::new(),
    }
  }

  fn alloc(&mut self, size: i32) -> i32 {
    let pq = self.free_blocks.pop().unwrap();
    let (p,q) = pq.split(size);
    self.free_blocks.push(p);
    self.used_blocks.insert(q.address, q.size);
    return q.address;
  }

  fn free(&mut self, address: i32) {
    #[cfg(feature = "debug_extra")]
    let size = self.used_blocks.remove(&address).expect(&format!("free: not an used address: {}", address));

    #[cfg(not(feature = "debug_extra"))]
    let size = self.used_blocks.remove(&address).expect("free: not an used adress");
    let elem = HeapElement::new(address, size);
    self.free_blocks.push(elem);
  }
}

#[derive(Debug,Clone,Copy)]
enum CInstruction {
  Add(usize, usize, usize),
  AddI(usize, usize, i32),
  And(usize, usize, usize),
  AndI(usize, usize, i32),
  AUIPC(usize, i32),
  BEq(usize, usize, usize),
  BGe(usize, usize, usize),
  BGeU(usize, usize, usize),
  BLt(usize, usize, usize),
  BLtU(usize, usize, usize),
  BNe(usize, usize, usize),
  Div(usize, usize, usize),
  DivU(usize, usize, usize),
  ECall,
  JAL(usize, usize),
  JALR(usize, usize, i32),
  LA(usize, i32, i32),
  LUI(usize, i32),
  LB(usize, usize, i32),
  LH(usize, usize, i32),
  LW(usize, usize, i32),
  Mul(usize, usize, usize),
  Mulh(usize, usize, usize),
  Mulhsu(usize, usize, usize),
  Mulhu(usize, usize, usize),
  Or(usize, usize, usize),
  OrI(usize, usize, i32),
  Rem(usize, usize, usize),
  RemU(usize, usize, usize),
  SB(usize, usize, i32),
  SH(usize, usize, i32),
  SW(usize, usize, i32),
  SLL(usize, usize, usize),
  SLLI(usize, usize, i32),
  SLT(usize, usize, usize),
  SLTI(usize, usize, i32),
  SLTIU(usize, usize, i32),
  SLTU(usize, usize, usize),
  SRA(usize, usize, usize),
  SRAI(usize, usize, i32),
  SRL(usize, usize, usize),
  SRLI(usize, usize, i32),
  Sub(usize, usize, usize),
  XOr(usize, usize, usize),
  XOrI(usize, usize, i32),
  Blank,
  BRK,
}

#[derive(Debug,Clone,Copy)]
enum SoundCmd {
  Play(usize, bool, u32, u32),
  Stop(usize),
  Pause(usize),
  Resume(usize),
  Wait(usize),
  ResumeQueue(usize,usize)
}


#[cfg(feature = "graphics")]
pub fn interpret(text: Vec<Instruction>, data: Vec<Directive>, names: HashMap<Symbol,String>, sounds: Vec<Vec<u8>>) {
  let (tx, rx) = channel();
  let (ty, ry) = channel();
  let (tz, rz) = channel();
  let (tu, ru) = channel();
  let handle1 = thread::spawn(move || interpret_inner(text, data, tx, ry, tz, ru, names));
  let handle2 = thread::spawn(move || interpret_sound(sounds, rz, tu));
  if let Ok((w, h, sc, graphics_memory)) = rx.recv() {
    graphics_main(w, h, sc, graphics_memory, ty);
  }
  handle1.join();
}

#[cfg(not(feature = "graphics"))]
pub fn interpret(text: Vec<Instruction>, data: Vec<Directive>, names: HashMap<Symbol,String>, sounds: Vec<Vec<u8>>) {
  let (tz, rz) = channel();
  let (tu, ru) = channel();
  let handle = thread::spawn(move || interpret_sound(sounds, rz, tu));
  interpret_inner(text, data, (), (), tz, tu, names);
}

#[cfg(feature = "sound")]
fn interpret_sound(sounds: Vec<Vec<u8>>, rz: Receiver<SoundCmd>, tu: Sender<()>) {
  let mut stop_signals_r = Vec::new();
  for i in 0..sounds.len() {
    stop_signals_r.push(None::<Player>);
  }
  let stop_signals = Arc::new(Mutex::new(stop_signals_r));
  let ss = Arc::clone(&stop_signals);
  let mut handle = rodio::DeviceSinkBuilder::open_default_sink().expect("open default audio stream");
  handle.log_on_drop(false);

  macro_rules! sound_cmd {
    ($sound_id: ident, .$($t: tt)*) => {{
      let mut ssm = ss.lock().unwrap();
      if let Some(mut p) = ssm.remove($sound_id) {
        p.$($t)*;
        if p.empty() {
          ssm.insert($sound_id, None);
        } else {
          ssm.insert($sound_id, Some(p));
        }
      } else {
        ssm.insert($sound_id, None);
      }
    }};
  }

  loop {
    if let Ok(cmd) = rz.recv() {
      match cmd {
        SoundCmd::Play(sound_id,loops,start,end) => {
          let sound = Cursor::new(sounds[sound_id].clone());
          let source0 = Decoder::try_from(sound).unwrap();
          let source1 = source0.skip_duration(Duration::from_millis(start as u64));
          let source  = source1.take_duration(Duration::from_millis(end as u64));
          let player = rodio::Player::connect_new(&handle.mixer());
          if loops {
            player.append(source.repeat_infinite());
          } else {
            player.append(source);
          }
          let mut ssm = stop_signals.lock().unwrap();
          if let Some(mut p) = ssm.remove(sound_id) {
            p.stop();
          }
          ssm.insert(sound_id, Some(player));
        }
        SoundCmd::Stop(sound_id)   => sound_cmd!(sound_id, .stop()),
        SoundCmd::Pause(sound_id)  => sound_cmd!(sound_id, .pause()),
        SoundCmd::Resume(sound_id) => sound_cmd!(sound_id, .play()),
        SoundCmd::Wait(sound_id)   => {
          sound_cmd!(sound_id, .sleep_until_end());
          tu.send(());
        }
        SoundCmd::ResumeQueue(s1, s2) => {
          sound_cmd!(s2, .sleep_until_end());
          sound_cmd!(s1, .play());
        }
      }
    } else {
      break;
    }
  }
}

#[cfg(not(feature = "sound"))]
fn interpret_sound(sounds: Vec<Vec<u8>>, rz: Receiver<SoundCmd>, tu: Sender<()>) {}

fn interpret_inner(text: Vec<Instruction>, data: Vec<Directive>, tx: SenderP, ry: ReceiverQ, tz: Sender<SoundCmd>, ru: Receiver<()>, names: HashMap<Symbol,String>) {
  const INSTRUCTION_START: usize = 16777216;
  const MASK: [i32; 4] = [0x000000ff, 0x0000ff00, 0x00ff0000, 0xff000000u32 as i32];
  const SHIFT: [i32; 4] = [0, 8, 16, 24];

  let mut label_map = LabelMap::new(names);
  let mut registers = [0i32; 32];
  let mut memory = vec![0i32; 4194304];
  let mut instructions = vec![CInstruction::Blank; 1048576];
  let mut io_memory = vec![0i32; 16384];

  #[cfg(feature = "graphics")]
  let mut graphics_memory: Option<Arc<Mutex<Vec<i32>>>> = None;

  #[cfg(feature = "graphics")]
  let mut layer_data: Option<(Vec<Vec<i32>>, Vec<usize>)>  = None;

  #[cfg(feature = "graphics")]
  let mut gwidth = 0;

  #[cfg(feature = "graphics")]
  let mut gheight = 0;

  #[cfg(feature = "graphics")]
  let mut window_future: Option<Pin<Box<dyn Future<Output = ()>>>> = None;

  let mut ndata = Vec::new();
  for directive in data {
    match directive {
      a @ (Directive::Word(_, _) | Directive::Byte(_,_)) => {
        ndata.push(a);
      }
      Directive::String(symbol, value) => {
        let mut dt: Vec<_> = value.bytes().map(|x| x as i8).collect();
        dt.push(0);
        ndata.push(Directive::Byte(symbol, dt)); 
      }
    }
  }

  let mut i = 0;
  for directive in ndata {
    match directive {
      Directive::Word(symbol, values) => {
        if i & 3 != 0 {
          i = i + (4 - (i & 3));
        }
        label_map.insert(symbol, i);
        let mut j = i >> 2;
        for value in values {
          memory[j] = value;
          j += 1;
        }
        i = j << 2;
      }
      Directive::Byte(symbol, values) => {
        label_map.insert(symbol, i);
        let mut k = 0;
        let mut j = i >> 2;
        match i & 3 {
          3 => {
            memory[j] = ((values[0] as i32) << 24) | (memory[j] & 0x00ffffff);
            j += 1;
            k = 1;
          }
          2 => {
            memory[j] = ((values[1] as i32) << 24) |
                        ((values[0] as i32) << 16) | (memory[j] & 0x0000ffff);
            j += 1;
            k = 2;
          }
          1 => {
            memory[j] = ((values[2] as i32) << 24) |
                        ((values[1] as i32) << 16) |
                        ((values[0] as i32) <<  8) | (memory[j] & 0x000000ff);
            j += 1;
            k = 3;
          }
          _ => {}
        }
        if values.len() >= 3 {
          while k < values.len()-3 {
            memory[j] = ((values[k+3] as i32) << 24) |
                        ((values[k+2] as i32) << 16) |
                        ((values[k+1] as i32) <<  8) |
                        (values[k] as i32);
            j += 1;
            k += 4;
          }
        }
        match values.len() - k {
          3 => {
            memory[j] = ((values[k+2] as i32) << 16) |
                        ((values[k+1] as i32) << 8)  |
                        ((values[k]   as i32))       | ((memory[j] as u32) & 0xff000000) as i32;
            i = (j << 2) + 3;
          }
          2 => {
            memory[j] = ((values[k+1] as i32) << 8) |
                        ((values[k]   as i32))      | ((memory[j] as u32) & 0xffff0000) as i32;
            i = (j << 2) + 2;
          }
          1 => {
            memory[j] = (values[k] as i32) | ((memory[j] as u32) & 0xffffff00) as i32;
            i = (j << 2) + 1;
          }
          _ => { i = j << 2; }
        }
      }
      _ => unreachable!()
    }
  }

  i = INSTRUCTION_START;
  for instruction in &text {
    match instruction {
      Instruction::Label(label) => {
        label_map.insert(*label, i);
      }
      Instruction::Blank => {}
      _ => { i += 4; }
    }
  }

  let mut j = 0;
  for instruction in text {
    if let (Instruction::Blank | Instruction::Label(_)) = instruction {
      continue;
    }
    instructions[j] = match instruction {
      Instruction::Add(r0, r1, r2) => CInstruction::Add(r0.number(), r1.number(), r2.number()),
      Instruction::AddI(r0, r1, imm) => CInstruction::AddI(r0.number(), r1.number(), imm as i32),
      Instruction::And(r0, r1, r2) => CInstruction::And(r0.number(), r1.number(), r2.number()),
      Instruction::AndI(r0, r1, imm) => CInstruction::AndI(r0.number(), r1.number(), imm as i32),
      Instruction::AUIPC(r0, imm) => CInstruction::AUIPC(r0.number(), imm as i32),
      Instruction::BEq(r0, r1, addr) => CInstruction::BEq(r0.number(), r1.number(), label_map[&addr]),
      Instruction::BGe(r0, r1, addr) => CInstruction::BGe(r0.number(), r1.number(), label_map[&addr]),
      Instruction::BGeU(r0, r1, addr) => CInstruction::BGeU(r0.number(), r1.number(), label_map[&addr]),
      Instruction::BLt(r0, r1, addr) => CInstruction::BLt(r0.number(), r1.number(), label_map[&addr]),
      Instruction::BLtU(r0, r1, addr) => CInstruction::BLtU(r0.number(), r1.number(), label_map[&addr]),
      Instruction::BNe(r0, r1, addr) => CInstruction::BNe(r0.number(), r1.number(), label_map[&addr]),
      Instruction::Div(r0, r1, r2) => CInstruction::Div(r0.number(), r1.number(), r2.number()),
      Instruction::DivU(r0, r1, r2) => CInstruction::DivU(r0.number(), r1.number(), r2.number()),
      Instruction::ECall => CInstruction::ECall,
      Instruction::JAL(r0, addr) => CInstruction::JAL(r0.number(), label_map[&addr]),
      Instruction::JALR(r0, r1, imm) => CInstruction::JALR(r0.number(), r1.number(), imm as i32),
      Instruction::LA(r0, addr, imm) => CInstruction::LA(r0.number(), label_map[&addr] as i32, imm as i32),
      Instruction::LUI(r0, imm) => CInstruction::LUI(r0.number(), imm as i32),
      Instruction::LB(r0, r1, imm) => CInstruction::LB(r0.number(), r1.number(), imm as i32),
      Instruction::LH(r0, r1, imm) => CInstruction::LH(r0.number(), r1.number(), imm as i32),
      Instruction::LW(r0, r1, imm) => CInstruction::LW(r0.number(), r1.number(), imm as i32),
      Instruction::Mul(r0, r1, r2) => CInstruction::Mul(r0.number(), r1.number(), r2.number()),
      Instruction::Mulh(r0, r1, r2) => CInstruction::Mulh(r0.number(), r1.number(), r2.number()),
      Instruction::Mulhsu(r0, r1, r2) => CInstruction::Mulhsu(r0.number(), r1.number(), r2.number()),
      Instruction::Mulhu(r0, r1, r2) => CInstruction::Mulhu(r0.number(), r1.number(), r2.number()),
      Instruction::Or(r0, r1, r2) => CInstruction::Or(r0.number(), r1.number(), r2.number()),
      Instruction::OrI(r0, r1, imm) => CInstruction::OrI(r0.number(), r1.number(), imm as i32),
      Instruction::Rem(r0, r1, r2) => CInstruction::Rem(r0.number(), r1.number(), r2.number()),
      Instruction::RemU(r0, r1, r2) => CInstruction::RemU(r0.number(), r1.number(), r2.number()),
      Instruction::SB(r0, r1, imm) => CInstruction::SB(r0.number(), r1.number(), imm as i32),
      Instruction::SH(r0, r1, imm) => CInstruction::SH(r0.number(), r1.number(), imm as i32),
      Instruction::SW(r0, r1, imm) => CInstruction::SW(r0.number(), r1.number(), imm as i32),
      Instruction::SLL(r0, r1, r2) => CInstruction::SLL(r0.number(), r1.number(), r2.number()),
      Instruction::SLLI(r0, r1, imm) => CInstruction::SLLI(r0.number(), r1.number(), imm as i32),
      Instruction::SLT(r0, r1, r2) => CInstruction::SLT(r0.number(), r1.number(), r2.number()),
      Instruction::SLTI(r0, r1, imm) => CInstruction::SLTI(r0.number(), r1.number(), imm as i32),
      Instruction::SLTIU(r0, r1, imm) => CInstruction::SLTIU(r0.number(), r1.number(), imm as i32),
      Instruction::SLTU(r0, r1, r2) => CInstruction::SLTU(r0.number(), r1.number(), r2.number()),
      Instruction::SRA(r0, r1, r2) => CInstruction::SRA(r0.number(), r1.number(), r2.number()),
      Instruction::SRAI(r0, r1, imm) => CInstruction::SRAI(r0.number(), r1.number(), imm as i32),
      Instruction::SRL(r0, r1, r2) => CInstruction::SRL(r0.number(), r1.number(), r2.number()),
      Instruction::SRLI(r0, r1, imm) => CInstruction::SRLI(r0.number(), r1.number(), imm as i32),
      Instruction::Sub(r0, r1, r2) => CInstruction::Sub(r0.number(), r1.number(), r2.number()),
      Instruction::XOr(r0, r1, r2) => CInstruction::XOr(r0.number(), r1.number(), r2.number()),
      Instruction::XOrI(r0, r1, imm) => CInstruction::XOrI(r0.number(), r1.number(), imm as i32),
      Instruction::Blank => CInstruction::Blank,
      Instruction::Label(_) => CInstruction::Blank,
      Instruction::BRK => CInstruction::BRK,
    };
    j += 1;
    i += 4;
  }

  registers[Register::SP.number()] = (INSTRUCTION_START - 4) as i32;
  const HEAP_START: i32 = (INSTRUCTION_START >> 1) as i32;
  const HEAP_END: i32 = (INSTRUCTION_START - 4) as i32;

  let mut heap = HeapManager::new(HEAP_START, HEAP_END - HEAP_START);
  let mut pc = 0;
  let mut break_on = -1;
  while pc < i {
    let ppc = pc;
    registers[0] = 0;
    let inst;
    if break_on == 0 {
      inst = CInstruction::BRK;
      break_on = -1;
    } else {
      if break_on > 0 {
        if break_on == 1 {
          println!("{:?}", instructions[pc]);
        }
        break_on -= 1;
      }
      pc += 1;
      inst = instructions[ppc];
    }
    match inst {
      CInstruction::Add(r0, r1, r2) => {
        registers[r0] = registers[r1].wrapping_add(registers[r2]);
      }
      CInstruction::AddI(r0, r1, imm) => {
        registers[r0] = registers[r1].wrapping_add(imm);
      }
      CInstruction::And(r0, r1, r2) => {
        registers[r0] = registers[r1] & registers[r2];
      }
      CInstruction::AndI(r0, r1, imm) => {
        registers[r0] = registers[r1] & imm;
      }
      CInstruction::AUIPC(r0, imm) => {
        registers[r0] = (pc as i32) + imm;
      }
      CInstruction::BEq(r0, r1, addr) => {
        if registers[r0] == registers[r1] {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::BGe(r0, r1, addr) => {
        if registers[r0] >= registers[r1] {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::BGeU(r0, r1, addr) => {
        if (registers[r0] as u32) >= (registers[r1] as u32) {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::BLt(r0, r1, addr) => {
        if registers[r0] < registers[r1] {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::BLtU(r0, r1, addr) => {
        if registers[r0] >= registers[r1] {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::BNe(r0, r1, addr) => {
        if registers[r0] != registers[r1] {
          pc = (addr - INSTRUCTION_START) >> 2;
        }
      }
      CInstruction::Div(r0, r1, r2) => {
        registers[r0] = registers[r1] / registers[r2];
      }
      CInstruction::DivU(r0, r1, r2) => {
        registers[r0] = ((registers[r1] as u32) / (registers[r2] as u32)) as i32;
      }
      CInstruction::ECall => {
        match registers[17] {
          1 => {
            print!("{}", registers[10]);
          }
          4 => {
            let mut k = registers[10] as usize;
            let mut v = Vec::new();
            loop {
              let b = (memory[k >> 2] & MASK[k & 3]) >> SHIFT[k & 3];
              if b == 0 || k >= INSTRUCTION_START {
                break;
              }
              v.push(b as u8);
              k += 1;
            }
            print!("{}", str::from_utf8(&v).unwrap_or(""));
          }
          9 => {
            let size = registers[10];
            registers[10] = heap.alloc(size);
          }
          10 => {
            return;
          }
          11 => {
            print!("{}", (registers[10] as u8) as char);
          }

          32 => {
            let d = registers[10] as u32;
            sleep(Duration::from_millis(d as u64));
          }

          300 => {
            let a = registers[10] as usize;
            let b = registers[11] as usize;
            let n = registers[12] as usize;

            #[cfg(feature = "graphics")]
            if a >= 0x4000_0000 && a < 0xffff_0000 && let Some(gm) = &graphics_memory {
              if b >= 0x4000_0000 && b < 0xffff_0000 {
                let k0 = (a - 0x4000_0000) >> 2;
                let k1 = (b - 0x4000_0000) >> 2;
                let mut mem = gm.lock().unwrap();
                for i in 0..n {
                  mem[k0+i] = mem[k1+i];
                }
              } else if b >= 0xffff_0000 {
                let k0 = (a - 0x4000_0000) >> 2;
                let k1 = (b & 0x0000_ffff) >> 2;
                let mut mem = gm.lock().unwrap();
                for i in 0..n {
                  mem[k0+i] = io_memory[k1+i];
                }
              } else {
                let k0 = (a - 0x4000_0000) >> 2;
                let k1 = b >> 2;
                let mut mem = gm.lock().unwrap();
                for i in 0..n {
                  mem[k0+i] = memory[k1+i];
                }
              }
              continue;
            } else if b >= 0x4000_0000 && b < 0xffff_0000 && let Some(gm) = &graphics_memory {
              if a >= 0xffff_0000 {
                let k0 = (a & 0x0000_ffff) >> 2;
                let k1 = (b - 0x4000_0000) >> 2;
                let mut mem = gm.lock().unwrap();
                for i in 0..n {
                  io_memory[k0+i] = mem[k1+i];
                }
              } else {
                let k0 = a >> 2;
                let k1 = (b - 0x4000_0000) >> 2;
                let mem = gm.lock().unwrap();
                for i in 0..n {
                  memory[k0+i] = mem[k1+i];
                }
              }
              continue;
            }

            if a >= 0xffff_0000 {
              if b >= 0xffff_0000 {
                let k0 = (a & 0x0000_ffff) >> 2;
                let k1 = (b & 0x0000_ffff) >> 2;
                for i in 0..n {
                  io_memory[k0+i] = io_memory[k1+i];
                }
              } else {
                let k0 = (a & 0x0000_ffff) >> 2;
                let k1 = b >> 2;
                for i in 0..n {
                  io_memory[k0+i] = memory[k1+i];
                }
              }
            } else {
              if b >= 0xffff_0000 {
                let k0 = a >> 2;
                let k1 = (b & 0x0000_ffff) >> 2;
                for i in 0..n {
                  memory[k0+i] = io_memory[k1+i];
                }
              } else {
                let k0 = a >> 2;
                let k1 = b >> 2;
                for i in 0..n {
                  memory[k0+i] = memory[k1+i];
                }
              }
            }
          }

          301 => {
            let address = registers[10];
            heap.free(address);
          }

          400 => {
            let sound_id = registers[10] as usize;
            let loops = registers[11] != 0;
            let start = registers[12] as u32;
            let end = registers[13] as u32;
            tz.send(SoundCmd::Play(sound_id, loops, start, end));
          }

          401 => {
            let sound_id = registers[10] as usize;
            tz.send(SoundCmd::Stop(sound_id));
          }

          402 => {
            let sound_id = registers[10] as usize;
            tz.send(SoundCmd::Pause(sound_id));
          }

          403 => {
            let sound_id = registers[10] as usize;
            tz.send(SoundCmd::Resume(sound_id));
          }

          404 => {
            let sound_id = registers[10] as usize;
            tz.send(SoundCmd::Wait(sound_id));
            ru.recv().expect("Could not wait for sound");
          }

          405 => {
            let sound_id1 = registers[10] as usize;
            let sound_id2 = registers[11] as usize;
            tz.send(SoundCmd::ResumeQueue(sound_id1, sound_id2));
          }

          #[cfg(feature = "graphics")]
          n @ 128..256 => {
            match n-128 {
              0 => {
                if registers[10] > 0 && registers[11] > 0 && graphics_memory.is_none() {
                  gwidth = registers[10] as usize;
                  gheight = registers[11] as usize;

                  let sz = (registers[10] * registers[11] + 4096) as usize; 
                  let mut gm = vec![0i32; sz];
                  let mut ly1 = vec![0i32; sz];
                  let mut ly2 = vec![0i32; sz];
                  let mut ly3 = vec![0i32; sz];
                  let mut ly4 = vec![0i32; sz];
                  let mut which = vec![0usize; sz];
                  layer_data = Some((vec![ly1, ly2, ly3, ly4], which));

                  gm[0] = 1;
                  gm[1] = 1;
                  gm[3] = 60;

                  let gp = Arc::new(Mutex::new(gm));
                  graphics_memory = Some(Arc::clone(&gp));
                  tx.send((registers[10] as u32, registers[11] as u32, registers[12] as u32, gp));
                }
              }
              1 => {
                if let Some(gm) = &graphics_memory {
                  let mut m = gm.lock().unwrap();
                  m[0] = 0;
                }
              }
              2 => {
                if let Some((layers,which)) = &mut layer_data {
                  let mut k  = (registers[10] as usize) >> 2;
                  let mut x  = registers[11];
                  let mut y  = registers[12];
                  let mut ly = registers[13] as usize;
                  let mut inv_x = (registers[10] & 1) == 1;
                  let mut inv_y = (registers[10] & 2) == 2;

                  let mut w = memory[k];
                  let mut h = memory[k+1];
                  k += 2;

                  let gw = gwidth as i32;
                  let gh = gheight as i32;

                  macro_rules! load {
                    ($interval_x: expr, $interval_y: expr) => {
                      for j in $interval_y {
                        for i in $interval_x {
                          if i >= 0 && i < gw && j >= 0 && j < gh && ((memory[k] as u32) & 0xff000000) != 0 {
                            let t = (i + j*gw) as usize;
                            layers[ly][t] = memory[k];
                            if which[t] < ly {
                              which[t] = ly;
                            }
                          }
                          k += 1;
                        }
                      }
                    }
                  }

                  if inv_x && inv_y {
                    load!((x..(x+w)).rev(), (y..(y+h)).rev())
                  } else if inv_x {
                    load!((x..(x+w)).rev(), y..(y+h))
                  } else if inv_y {
                    load!(x..(x+w), (y..(y+h)).rev())
                  } else {
                    load!(x..(x+w), y..(y+h))
                  }
                }
              }
              3 => {
                if let Some((layers,which)) = &mut layer_data {
                  let mut k  = (registers[10] as usize) >> 2;
                  let mut x  = registers[11];
                  let mut y  = registers[12];
                  let mut ly = registers[13] as usize;

                  let mut w = memory[k];
                  let mut h = memory[k+1];
 
                  let sx = x.max(0) as usize;
                  let sy = y.max(0) as usize;
                  let fx = (w+x).min(gwidth as i32).max(0) as usize;
                  let fy = (h+y).min(gheight as i32).max(0) as usize;

                  for j in sy..fy {
                    for i in sx..fx {
                      let t = i + j*gwidth;
                      layers[ly][t] = 0;
                      if which[t] == ly {
                        for c in 0..ly {
                          if layers[ly-c-1][t] != 0 {
                            which[t] = ly-c-1;
                            break;
                          }
                        }
                      }
                    }
                  }
                }
              }

              4 => {
                if let Some((layers,which)) = &layer_data {
                  if let Some(gm) = &graphics_memory {
                    let mut x = registers[10];
                    let mut y = registers[11];
                    let mut w = registers[12];
                    let mut h = registers[13];

                    let sx = x.max(0) as usize;
                    let sy = y.max(0) as usize;
                    let fx = (w+x).min(gwidth as i32).max(0) as usize;
                    let fy = (h+y).min(gheight as i32).max(0) as usize;

                    let mut m = gm.lock().unwrap();
                    for j in sy..fy {
                      for i in sx..fx {
                        let t = i + j*gwidth;
                        m[t+1024] = layers[which[t]][t];
                      }
                    }
                  }
                }
              }

              5 => {
                if let Some(gm) = &graphics_memory {
                  let mut m = gm.lock().unwrap();
                  m[2] = registers[10];
                }
                ry.recv();
              }

              _ => {}
            }
          }
          _ => {}
        }
      }
      CInstruction::JAL(r0, addr) => {
        registers[r0] = ((pc << 2) + INSTRUCTION_START) as i32;
        pc = (addr - INSTRUCTION_START) >> 2;
      }
      CInstruction::JALR(r0, r1, imm) => {
        registers[r0] = ((pc << 2) + INSTRUCTION_START) as i32;
        pc = (imm as usize) + (((registers[r1] as usize) - INSTRUCTION_START) >> 2);
      }
      CInstruction::LA(r0, addr, imm) => {
        registers[r0] = addr + imm;
      }
      CInstruction::LUI(r0, imm) => {
        registers[r0] = imm << 12;
      }
      CInstruction::LB(r0, r1, imm) => {
        let k = (registers[r1] + imm) as usize;

        #[cfg(feature = "graphics")]
        if k < 0xffff0000 && k >= 0x40000000 && let Some(gm) = &graphics_memory { 
          let m = gm.lock().unwrap();
          let k0 = k - 0x40000000;
          registers[r0] = (m[k0>>2] & MASK[k0&3]) >> SHIFT[k0&3];
          continue;
        }

        if k >= 0xffff0000 {
          let k0 = k & 0xffff;
          registers[r0] = (io_memory[k0>>2] & MASK[k0&3]) >> SHIFT[k0&3];
        } else {
          registers[r0] = (memory[k>>2] & MASK[k&3]) >> SHIFT[k&3];
        }
      }
      CInstruction::LH(r0, r1, imm) => {
        todo!();
      }
      CInstruction::LW(r0, r1, imm) => {
        let k = (registers[r1] + imm) as usize;

        #[cfg(feature = "graphics")]
        if k < 0xffff0000 && k >= 0x40000000 && let Some(gm) = &graphics_memory { 
          let m = gm.lock().unwrap();
          let k0 = k - 0x40000000;
          registers[r0] = m[k0>>2];
          continue;
        }

        if k >= 0xffff0000 {
          let k0 = k & 0xffff;
          registers[r0] = io_memory[k0>>2];
        } else {
          registers[r0] = memory[k>>2];
        }
      }
      CInstruction::Mul(r0, r1, r2) => {
        registers[r0] = registers[r1] * registers[r2];
      }
      CInstruction::Mulh(r0, r1, r2) => {
        registers[r0] = (((registers[r1] as i64) * (registers[r2] as i64)) >> 32) as i32;
      }
      CInstruction::Mulhsu(r0, r1, r2) => {
        todo!();
      }
      CInstruction::Mulhu(r0, r1, r2) => {
        registers[r0] = (((registers[r1] as u64) * (registers[r2] as u64)) >> 32) as i32;
      }
      CInstruction::Or(r0, r1, r2) => {
        registers[r0] = registers[r1] | registers[r2];
      }
      CInstruction::OrI(r0, r1, imm) => {
        registers[r0] = registers[r1] | imm;
      }
      CInstruction::Rem(r0, r1, r2) => {
        registers[r0] = registers[r1] % registers[r2];
      }
      CInstruction::RemU(r0, r1, r2) => {
        registers[r0] = ((registers[r1] as u32) % (registers[r2] as u32)) as i32;
      }
      CInstruction::SB(r0, r1, imm) => {
        let k = (registers[r1] + imm) as usize;

        #[cfg(feature = "graphics")]
        if k < 0xffff0000 && k >= 0x40000000 && let Some(gm) = &graphics_memory { 
          let mut m = gm.lock().unwrap();
          let k0 = k - 0x40000000;
          m[k0>>2] = (m[k0>>2] & !MASK[k0&3]) | (registers[r0] << SHIFT[k0&3]);
          continue;
        }

        if k >= 0xffff0000 {
          let k0 = k & 0xffff;
          io_memory[k0>>2] = (io_memory[k0>>2] & !MASK[k0&3]) | (registers[r0] << SHIFT[k0&3]);
        } else {
          memory[k>>2] = (memory[k>>2] & !MASK[k&3]) | (registers[r0] << SHIFT[k&3]);
        }
      }
      CInstruction::SH(r0, r1, imm) => {
        todo!();
      }
      CInstruction::SW(r0, r1, imm) => {
        let k = (registers[r1] + imm) as usize;

        #[cfg(feature = "graphics")]
        if k < 0xffff0000 && k >= 0x40000000 && let Some(gm) = &graphics_memory { 
          let mut m = gm.lock().unwrap();
          let k0 = k - 0x40000000;
          m[k0>>2] = registers[r0];
          continue;
        }

        if k >= 0xffff0000 {
          let k0 = k & 0xffff;
          io_memory[k0>>2] = registers[r0];
        } else {
          memory[k>>2] = registers[r0];
        }
      }
      CInstruction::SLL(r0, r1, r2) => {
        registers[r0] = registers[r1] << registers[r2];
      }
      CInstruction::SLLI(r0, r1, imm) => {
        registers[r0] = registers[r1] << imm;
      }
      CInstruction::SLT(r0, r1, r2) => {
        registers[r0] = if registers[r1] < registers[r2] {1} else {0};
      }
      CInstruction::SLTI(r0, r1, imm) => {
        registers[r0] = if registers[r1] < imm {1} else {0};
      }
      CInstruction::SLTIU(r0, r1, imm) => {
        registers[r0] = if (registers[r1] as u32) < (imm as u32) {1} else {0};
      }
      CInstruction::SLTU(r0, r1, r2) => {
        registers[r0] = if (registers[r1] as u32) < (registers[r2] as u32) {1} else {0};
      }
      CInstruction::SRA(r0, r1, r2) => {
        registers[r0] = registers[r1] >> registers[r2];
      }
      CInstruction::SRAI(r0, r1, imm) => {
        registers[r0] = registers[r1] >> imm;
      }
      CInstruction::SRL(r0, r1, r2) => {
        registers[r0] = ((registers[r1] as u32) >> (registers[r2] as u32)) as i32;
      }
      CInstruction::SRLI(r0, r1, imm) => {
        registers[r0] = ((registers[r1] as u32) >> (imm as u32)) as i32;
      }
      CInstruction::Sub(r0, r1, r2) => {
        registers[r0] = registers[r1].wrapping_sub(registers[r2]);
      }
      CInstruction::XOr(r0, r1, r2) => {
        registers[r0] = registers[r1] ^ registers[r2];
      }
      CInstruction::XOrI(r0, r1, imm) => {
        registers[r0] = registers[r1] ^ imm;
      }
      CInstruction::Blank => {}
      CInstruction::BRK => {
        let mut stdin = std::io::stdin();
        loop {
          let mut line = String::new();
          stdin.lock().read_line(&mut line);
          match line.trim() {
            "continue" => break,
            "stack" => {
              let mut i = registers[2] as usize;
              let mut j = 0;
              while i < INSTRUCTION_START {
                println!("{}: {}", j, memory[i >> 2]);
                j += 1;
                i += 4;
              }
            }
            "registers" => {
              for i in 0..32 {
                println!("{}: {}", i, registers[i]);
              }
            }
            "step" => {
              break_on = 1;
              break;
            }
            s => {
              if s.starts_with("step") {
                break_on = s.strip_prefix("step").unwrap().parse().unwrap_or(-1);
                break;
              }
            }
          }
        }
      }
    }
  }
}
