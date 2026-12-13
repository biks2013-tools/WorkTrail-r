//! The file formats WorkTrail-r reads and writes itself, apart from the tree (docs/design/project-design.md,
//! section 3.2): ports of upstream's `src/lib/`. Pure: bytes in, bytes or text out; no tree, no clock, no
//! settings.

pub mod js;
pub mod office_diagram;
pub mod ooxml_read;
pub mod ooxml_write;
pub mod picture;
pub mod zip;
