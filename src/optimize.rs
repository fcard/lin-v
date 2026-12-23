use crate::ast::*;
use crate::machine_ast::*;
use std::collections::{HashMap,HashSet};

pub fn optimize(text: Vec<Instruction>) -> Vec<Instruction> {
  let no_nops = remove_nops(text);
  let joined_assigns = join_assigns(no_nops);
  return joined_assigns;
}

fn join_assigns(mut text: Vec<Instruction>) -> Vec<Instruction> {
  use Register::*;
  let mut i = 0;
  let mut j = 0;
  while i < text.len() {
    j += 1;
    let inst = text[i];
    let rdo;
    let rs1o;
    let rs2o;
    let mut found = true;
    let insto: Box<dyn Fn(Register) -> Instruction>;
    match inst {
      Instruction::Add(rd, rs1, rs2) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs1), Some(rs2));
        insto = Box::new(move |rdp| Instruction::Add(rdp,rs1,rs2));
      }
      Instruction::AddI(rd, rs, n) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs), None);
        insto = Box::new(move |rdp| Instruction::AddI(rdp,rs,n));
      }
      Instruction::And(rd, rs1, rs2) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs1), Some(rs2));
        insto = Box::new(move |rdp| Instruction::And(rdp,rs1,rs2));
      }
      Instruction::AndI(rd, rs, n) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs), None);
        insto = Box::new(move |rdp| Instruction::AndI(rdp,rs,n));
      }
      Instruction::Div(rd, rs1, rs2) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs1), Some(rs2));
        insto = Box::new(move |rdp| Instruction::Div(rdp,rs1,rs2));
      }
      Instruction::DivU(rd, rs1, rs2) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs1), Some(rs2));
        insto = Box::new(move |rdp| Instruction::DivU(rdp,rs1,rs2));
      }
      Instruction::LA(rd, label, offset) => {
        (rdo, rs1o, rs2o) = (rd, None, None);
        insto = Box::new(move |rdp| Instruction::LA(rdp,label,offset));
      }
      Instruction::LUI(rd, n) => {
        (rdo, rs1o, rs2o) = (rd, None, None);
        insto = Box::new(move |rdp| Instruction::LUI(rdp,n));
      }
      Instruction::LB(rd, rs, n) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs), None);
        insto = Box::new(move |rdp| Instruction::LB(rdp,rs,n));
      }
      Instruction::LH(rd, rs, n) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs), None);
        insto = Box::new(move |rdp| Instruction::LH(rdp,rs,n));
      }
      Instruction::LW(rd, rs, n) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs), None);
        insto = Box::new(move |rdp| Instruction::LW(rdp,rs,n));
      }
      Instruction::Mul(rd, rs1, rs2) => {
        (rdo, rs1o, rs2o) = (rd, Some(rs1), Some(rs2));
        insto = Box::new(move |rdp| Instruction::Mul(rdp,rs1,rs2));
      }
      _ => {
        (rdo, rs1o, rs2o) = (Register::Zero, None, None);
        insto = Box::new(|rdp| Instruction::Blank);
        found = false;
      }
    }
    if found {
      while j < text.len() {
        match text[j] {
          Instruction::Add(rdx, rs1x, rs2x) => {
            if (rs1x == Register::Zero && rs2x == rdo) ||
               (rs2x == Register::Zero && rs1x == rdo) {
              text[i] = Instruction::Blank;
              text[j] = insto(rdx);
            } else if Some(rdx) == rs1o || Some(rdx) == rs2o {
              break;
            }
          }
          Instruction::AddI(rdx, rs1x, 0) => {
            if rs1x == rdo {
              text[i] = Instruction::Blank;
              text[j] = insto(rdx);
            } else if Some(rdx) == rs1o || Some(rdx) == rs2o {
              break;
            }
          }
          _ => {
            break;
          }
        }
        j += 1;
      }
    }
    i = j;
  }
  return text;
}

fn remove_nops(text: Vec<Instruction>) -> Vec<Instruction> {
  let mut ntext = Vec::new();
  let mut found_labels = HashSet::new();

  let mut i = 0;
  let mut j = 0;
  while i < text.len() {
    j += 1;
    let inst = text[i];
    match inst {
      Instruction::Add(rd, rs1, rs2) => {
        if !((rd == rs2 && rs1 == Register::Zero) ||
             (rd == rs1 && rs2 == Register::Zero)) {
          ntext.push(inst);
        }
      }

      Instruction::AddI(rd, rs, 0) => {
        if !(rd == rs) {
          ntext.push(inst);
          if rs == Register::Zero {
            while j < text.len() {
              match text[j] {
                Instruction::Add(rdx, rs1x, rs2x) => {
                  if (rdx == rd) &&
                     (rs1x == rdx || rs1x == Register::Zero) &&
                     (rs2x == rdx || rs2x == Register::Zero) {
                    j += 1;
                  } else {
                    break;
                  }
                }
                Instruction::SLL(rdx, rs1x, rs2x) => {
                  if (rdx == rd) &&
                     ((rs1x == rd) || (rs2x == rd)) {
                    j += 1;
                  } else {
                    break;
                  }
                }
                Instruction::SRA(rdx, rs1x, rs2x) => {
                  if (rdx == rd) &&
                     ((rs1x == rd) || (rs2x == rd)) {
                    j += 1;
                  } else {
                    break;
                  }
                }
                Instruction::SLLI(rdx, rsx, n) => {
                  if (rdx == rd) && (rsx == rd) {
                    j += 1;
                  } else {
                    break;
                  }
                }
                Instruction::SRAI(rdx, rsx, n) => {
                  if (rdx == rd) && (rsx == rd) {
                    j += 1;
                  } else {
                    break;
                  }
                }
                _ => {
                  break;
                }
              }
            }
          }
        }
      }

      Instruction::Sub(rd, rs, Register::Zero) => {
        if !(rd == rs) {
          ntext.push(inst);
        }
      }

      Instruction::And(rd, rs1, rs2) => {
        if !(rd == rs1 && rd == rs2) {
          ntext.push(inst);
        }
      }

      Instruction::BEq(rs1, rs2, label) => {
        if found_labels.contains(&label) {
          ntext.push(inst);
        } else {
          let mut m0 = vec![];
          let mut m1 = vec![inst];
          let mut found = false;
          while let Instruction::Label(lb) = text[j] {
            if lb == label {
              j += 1;
              found = true;
              break;
            }
            m0.push(text[j]);
            m1.push(text[j]);
            j += 1;
          }
          if found {
            ntext.append(&mut m0);
          } else {
            ntext.append(&mut m1);
          }
        }
      }

      Instruction::BLt(rs1, rs2, label) => {
        if !(rs1 == rs2) {
          ntext.push(inst);
        }
      }

      Instruction::BLtU(rs1, rs2, label) => {
        if !(rs1 == rs2) {
          ntext.push(inst);
        }
      }

      Instruction::BNe(rs1, rs2, label) => {
        if !(rs1 == rs2) {
          ntext.push(inst);
        }
      }

      Instruction::JAL(Register::Zero, label) => {
        if found_labels.contains(&label) {
          ntext.push(inst);
        } else {
          let mut m0 = vec![];
          let mut m1 = vec![inst];
          let mut found = false;
          while let Instruction::Label(lb) = text[j] {
            if lb == label {
              j += 1;
              found = true;
              break;
            }
            m0.push(text[j]);
            m1.push(text[j]);
            j += 1;
          }
          if found {
            ntext.append(&mut m0);
          } else {
            ntext.append(&mut m1);
          }
        }
      }

      Instruction::SLL(rd, rs, Register::Zero) => {}
      Instruction::SLLI(rd, rs, 0) => {}
      Instruction::SRA(rd, rs, Register::Zero) => {}
      Instruction::SRAI(rd, rs, 0) => {}
      Instruction::Label(label) => {
        found_labels.insert(label);
        ntext.push(inst);
      }
      _ => {
        ntext.push(inst);
      }
    }
    i = j;
  }
  return ntext;
}

