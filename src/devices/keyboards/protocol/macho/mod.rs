//! GG's "macho" protocol (`macho-write-payload`, `macho-push-payload`): open `88`, buffer `03`, push `05`,
//! commit `EB`, deploy `89`. Spoken by the Apex 7 (`0x1612`, `0x1618`, `0x1652`) and the Apex Pro (`0x1610`,
//! `0x1614`, `0x1640`); each of the two has its own payload layout.

pub mod key_tables;
pub mod profile;
pub mod transfer;
