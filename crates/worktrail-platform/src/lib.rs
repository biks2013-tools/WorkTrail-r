//! What the core's ports are on a real machine (docs/design/project-design.md, section 3.4). The mail command, run as a
//! program, the machine's programs for pictures and PDFs, and other programs (the assistant's, a terminal).

pub mod machine;
pub mod mail;
pub mod programs;
pub mod web;

pub use machine::Machine;
pub use mail::ProcessMail;
pub use programs::SystemPrograms;
pub use web::SystemWeb;
