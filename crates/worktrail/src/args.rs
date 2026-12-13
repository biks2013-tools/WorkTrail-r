//! The arguments of the command line, read as upstream reads them: Node's `util.parseArgs` with `strict` and
//! `allowPositionals`, over the options of `commands.json` (upstream's `OPTIONS` table).

use serde::Deserialize;
use worktrail_core::Error;

#[derive(Debug, Clone, PartialEq)]
pub enum Given {
    Flag,
    Text(String),
    Many(Vec<String>),
}

/// The options given, in the order each first appeared.
#[derive(Debug, Default)]
pub struct Values(pub Vec<(String, Given)>);

impl Values {
    pub fn get(&self, name: &str) -> Option<&Given> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, g)| g)
    }

    /// Upstream's `str(values, name)`.
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name) {
            Some(Given::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// Upstream's `list(values, name)`.
    pub fn list(&self, name: &str) -> Vec<String> {
        match self.get(name) {
            Some(Given::Many(items)) => items.clone(),
            _ => Vec::new(),
        }
    }

    pub fn flag(&self, name: &str) -> bool {
        matches!(self.get(name), Some(Given::Flag))
    }

    fn put(&mut self, name: &str, value: Option<String>, repeatable: bool) {
        let at = self.0.iter().position(|(n, _)| n == name);
        let given = match (value, repeatable) {
            (None, _) => Given::Flag,
            (Some(text), false) => Given::Text(text),
            (Some(text), true) => {
                if let Some(Given::Many(items)) = at.map(|i| &mut self.0[i].1) {
                    items.push(text);
                    return;
                }
                Given::Many(vec![text])
            }
        };
        match at {
            Some(i) => self.0[i].1 = given,
            None => self.0.push((name.to_string(), given)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct OptionSpec {
    /// With its dashes: `--depth`.
    pub name: String,
    #[serde(rename = "takesValue")]
    pub takes_value: bool,
    pub repeatable: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommandSpec {
    pub name: String,
    pub options: Vec<OptionSpec>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommandTable {
    pub commands: Vec<CommandSpec>,
}

/// The options every command takes (upstream's `ALWAYS`), and their one-letter forms.
pub const ALWAYS: [(&str, bool, Option<char>); 5] =
    [("root", true, None), ("meetings-dir", true, None), ("mail-command", true, None), ("help", false, Some('h')), ("version", false, Some('V'))];

impl CommandTable {
    pub fn load() -> CommandTable {
        serde_json::from_str(include_str!("commands.json")).expect("commands.json is the table of commands")
    }

    pub fn command(&self, name: &str) -> Option<&CommandSpec> {
        self.commands.iter().find(|c| c.name == name)
    }

    /// (takes a value, may be repeated) for an option by its name without dashes.
    fn option(&self, name: &str) -> Option<(bool, bool)> {
        if let Some((_, takes_value, _)) = ALWAYS.iter().find(|(n, _, _)| *n == name) {
            return Some((*takes_value, false));
        }
        let dashed = format!("--{name}");
        self.commands.iter().flat_map(|c| &c.options).find(|o| o.name == dashed).map(|o| (o.takes_value, o.repeatable))
    }
}

fn usage(message: String) -> Error {
    Error::usage(message)
}

fn unknown(option: &str) -> Error {
    usage(format!(
        "Unknown option '{option}'. To specify a positional argument starting with a '-', place it at the end of the command after '--', as in '-- \"{option}\""
    ))
}

/// The options and the other arguments of a command line.
pub fn parse(table: &CommandTable, argv: &[String]) -> Result<(Values, Vec<String>), Error> {
    let mut values = Values::default();
    let mut positionals = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        i += 1;
        if arg == "--" {
            positionals.extend(argv[i..].iter().cloned());
            break;
        }
        // One or more one-letter options: only -h and -V exist, and neither takes a value.
        if arg.len() > 1 && arg.starts_with('-') && !arg.starts_with("--") {
            for letter in arg.chars().skip(1) {
                match ALWAYS.iter().find(|(_, _, short)| *short == Some(letter)) {
                    Some((name, _, _)) => values.put(name, None, false),
                    None => return Err(unknown(&format!("-{letter}"))),
                }
            }
            continue;
        }
        let Some(long) = arg.strip_prefix("--") else {
            positionals.push(arg.clone());
            continue;
        };
        let (name, inline) = match long.split_once('=') {
            Some((name, value)) => (name, Some(value.to_string())),
            None => (long, None),
        };
        let Some((takes_value, repeatable)) = table.option(name) else {
            return Err(unknown(&format!("--{name}")));
        };
        if !takes_value {
            if inline.is_some() {
                return Err(usage(format!("Option '--{name}' does not take an argument")));
            }
            values.put(name, None, false);
            continue;
        }
        let value = match inline {
            Some(value) => value,
            None => {
                let Some(next) = argv.get(i) else {
                    return Err(usage(format!("Option '--{name} <value>' argument missing")));
                };
                if next.len() > 1 && next.starts_with('-') {
                    return Err(usage(format!(
                        "Option '--{name}' argument is ambiguous.\nDid you forget to specify the option argument for '--{name}'?\nTo specify an option argument starting with a dash use '--{name}=-XYZ'."
                    )));
                }
                i += 1;
                next.clone()
            }
        };
        values.put(name, Some(value), repeatable);
    }
    Ok((values, positionals))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<(Values, Vec<String>), Error> {
        parse(&CommandTable::load(), &args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn options_and_positionals() {
        let (values, rest) = run(&["node", "add", "/", "A", "--kind=project", "--tag", "x", "--tag", "y", "--json"]).unwrap();
        assert_eq!(rest, ["node", "add", "/", "A"]);
        assert_eq!(values.text("kind"), Some("project"));
        assert_eq!(values.list("tag"), ["x", "y"]);
        assert!(values.flag("json"));
    }

    #[test]
    fn a_lone_dash_is_an_argument() {
        let (_, rest) = run(&["note", "add", "A", "-"]).unwrap();
        assert_eq!(rest, ["note", "add", "A", "-"]);
    }

    #[test]
    fn refusals() {
        assert!(run(&["--nothing"]).unwrap_err().message.starts_with("Unknown option '--nothing'."));
        assert_eq!(run(&["--kind"]).unwrap_err().message, "Option '--kind <value>' argument missing");
        assert_eq!(run(&["--json=1"]).unwrap_err().message, "Option '--json' does not take an argument");
        assert!(run(&["--kind", "--json"]).unwrap_err().message.starts_with("Option '--kind' argument is ambiguous."));
        assert_eq!(run(&["-x"]).unwrap_err().kind, "usage");
    }
}
