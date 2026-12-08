//! The on-board profile protocols, named as GG names them. A keyboard's product line and generation do not
//! decide its protocol: the full-size Apex Pro Gen 3 (`0x1640`) speaks `macho`, like the Apex 7 and the first
//! Apex Pro, while the Gen 3 TKL (`0x1642`) and Mini (`0x1648`) speak `apex_2022`, like the TKL 2023.

pub mod apex_2022;
pub mod macho;
