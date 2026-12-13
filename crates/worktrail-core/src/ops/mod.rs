//! The operations: one function per command of upstream, with typed arguments and a typed answer
//! (docs/design/project-design.md, section 3.3). This is the only door to the tree: the command line, the
//! assistant and every user interface call these and nothing below them.
//!
//! What a command does upstream between reading its arguments and printing its answer (`src/main.ts`) is here;
//! reading the arguments and printing are the command line's.

use crate::config::Config;
use crate::ports::{Clock, Ids, Mail, NoMachine, NoMail, NoPrograms, Pdf, Programs, Renderer, Svg, SystemClock, SystemIds};
use crate::store::Cx;
use crate::web_port::{NoWeb, Web};

pub mod decks;
pub mod documents;
pub mod files;
pub mod mail;
pub mod meetings;
pub mod settings;
pub mod trash;
pub mod tree;
pub mod web;
pub mod workstreams;

/// What every operation is given.
pub struct Context<'a> {
    pub config: &'a Config,
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn Ids,
    pub mail: &'a dyn Mail,
    /// Draws SVG pictures, makes PDFs of Office files, reads PDFs: what the machine has for them.
    pub svg: &'a dyn Svg,
    pub renderer: &'a dyn Renderer,
    pub pdf: &'a dyn Pdf,
    /// Runs other programs: the assistant's, a skill's scripts, a terminal.
    pub programs: &'a dyn Programs,
    /// The path of the program that is running, for the assistant to run it in its turn; none when nothing said.
    pub program: Option<String>,
    /// The way to the web (web search, web read).
    pub web: &'a dyn Web,
}

impl<'a> Context<'a> {
    /// With the system's clock and random ids, and no way to the mailbox.
    pub fn system(config: &'a Config) -> Context<'a> {
        Context { config, clock: &SystemClock, ids: &SystemIds, mail: &NoMail, svg: &NoMachine, renderer: &NoMachine, pdf: &NoMachine, programs: &NoPrograms, program: None, web: &NoWeb }
    }

    /// The same, with the port that runs the mail command.
    pub fn with_mail(self, mail: &'a dyn Mail) -> Context<'a> {
        Context { mail, ..self }
    }

    /// The same, with the machine's own programs for pictures and PDFs.
    pub fn with_machine(self, svg: &'a dyn Svg, renderer: &'a dyn Renderer, pdf: &'a dyn Pdf) -> Context<'a> {
        Context { svg, renderer, pdf, ..self }
    }

    /// The same, with the port that runs other programs and the path of this one.
    pub fn with_programs(self, programs: &'a dyn Programs, program: Option<String>) -> Context<'a> {
        Context { programs, program, ..self }
    }

    /// The same, with the port to the web.
    pub fn with_web(self, web: &'a dyn Web) -> Context<'a> {
        Context { web, ..self }
    }

    /// The moment written into a file that is made: UTC, seconds.
    pub(crate) fn second(&self) -> String {
        let now = crate::ports::iso(self.clock.now());
        format!("{}Z", &now[..19])
    }

    pub(crate) fn cx(&self) -> Cx<'_> {
        Cx { clock: self.clock, ids: self.ids }
    }
}
