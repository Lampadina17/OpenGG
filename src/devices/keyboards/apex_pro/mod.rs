//! The Apex Pro line, one module per generation.
//!
//! - Gen 3 (2024, current): full size `0x1640` (this module, protocol `macho`). The Gen 3 TKL `0x1642`, TKL
//!   Wireless `0x1644`/`0x1646` and Mini `0x1648` speak `apex_2022` and have no module of their own yet.
//! - TKL (2023): `0x1628`.
//! - The first Apex Pro (2019, `0x1610`) and its TKL (`0x1614`) run through the generic keyboard.

pub mod gen3;
pub mod tkl_2023;
