//! `tethys`: a headless probe over the fixture reader.
//!
//! Every command prints one JSON document on stdout. Exit status: 0 on success, 1 when
//! `validate` finds an unplayable channel, 2 for a typed open or read error, 64 for bad usage.

use std::io::{self, Write as _};
use std::process::ExitCode;

use serde_json::{Value, json};
use tethys_core::{BlockBox, Fixture, OpenError, ReadError, XzWindow, validate_playable};

const USAGE: &str = "\
usage:
  tethys describe <fixture-dir> [checkpoint]
  tethys surface  <fixture-dir> <checkpoint> <x0> <z0> <x1> <z1> <field>[,<field>...]
  tethys volume   <fixture-dir> <checkpoint> <x0> <y0> <z0> <x1> <y1> <z1> [<field>[,<field>...]]
  tethys validate <fixture-dir> <checkpoint>

Windows and boxes are half-open: [x0, x1), [y0, y1), [z0, z1), in signed cell or block units.
Volume fields default to solid_occupancy,material.";

/// The command succeeded.
const EXIT_OK: u8 = 0;
/// `validate` found a channel that cannot be played.
const EXIT_UNPLAYABLE: u8 = 1;
/// The fixture could not be opened or the read was refused.
const EXIT_ERROR: u8 = 2;
/// The arguments were wrong; the value is `EX_USAGE` from sysexits.
const EXIT_USAGE: u8 = 64;

enum Failure {
    Usage(String),
    Open(OpenError),
    Read(ReadError),
}

impl From<OpenError> for Failure {
    fn from(e: OpenError) -> Self {
        Self::Open(e)
    }
}

impl From<ReadError> for Failure {
    fn from(e: ReadError) -> Self {
        Self::Read(e)
    }
}

fn int(args: &[String], at: usize, name: &str) -> Result<i64, Failure> {
    args[at]
        .parse()
        .map_err(|_| Failure::Usage(format!("{name} must be an integer: {}", args[at])))
}

fn fields(list: &str) -> Vec<&str> {
    list.split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .collect()
}

fn to_json<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("results serialize to JSON")
}

/// Run one command and return its JSON document with the exit status it earns.
fn run(args: &[String]) -> Result<(Value, u8), Failure> {
    let usage = || Failure::Usage("wrong arguments".into());
    let command = args.first().ok_or_else(usage)?.as_str();
    match (command, args.len()) {
        ("describe", 2) => {
            let fixture = Fixture::open(&args[1])?;
            Ok((
                json!({ "fixture": fixture.id(), "checkpoints": to_json(&fixture.checkpoints().collect::<Vec<_>>()) }),
                EXIT_OK,
            ))
        }
        ("describe", 3) => {
            let snapshot = Fixture::open(&args[1])?.snapshot(&args[2])?;
            Ok((to_json(&snapshot.describe()), EXIT_OK))
        }
        ("surface", 8) => {
            let snapshot = Fixture::open(&args[1])?.snapshot(&args[2])?;
            let window = XzWindow {
                min: [int(args, 3, "x0")?, int(args, 4, "z0")?],
                max_exclusive: [int(args, 5, "x1")?, int(args, 6, "z1")?],
            };
            Ok((
                to_json(&snapshot.sample_surface(window, &fields(&args[7]))?),
                EXIT_OK,
            ))
        }
        ("volume", 9 | 10) => {
            let snapshot = Fixture::open(&args[1])?.snapshot(&args[2])?;
            let block_box = BlockBox {
                min: [
                    int(args, 3, "x0")?,
                    int(args, 4, "y0")?,
                    int(args, 5, "z0")?,
                ],
                max_exclusive: [
                    int(args, 6, "x1")?,
                    int(args, 7, "y1")?,
                    int(args, 8, "z1")?,
                ],
            };
            let list = args
                .get(9)
                .map_or("solid_occupancy,material", String::as_str);
            Ok((
                to_json(&snapshot.sample_volume(block_box, &fields(list))?),
                EXIT_OK,
            ))
        }
        ("validate", 3) => {
            let snapshot = Fixture::open(&args[1])?.snapshot(&args[2])?;
            let report = validate_playable(&snapshot);
            let status = if report.playable {
                EXIT_OK
            } else {
                EXIT_UNPLAYABLE
            };
            Ok((to_json(&report), status))
        }
        _ => Err(usage()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (document, status) = match run(&args) {
        Ok(done) => done,
        Err(Failure::Open(e)) => (
            json!({ "error": to_json(&e), "message": e.to_string() }),
            EXIT_ERROR,
        ),
        Err(Failure::Read(e)) => (
            json!({ "error": to_json(&e), "message": e.to_string() }),
            EXIT_ERROR,
        ),
        Err(Failure::Usage(message)) => {
            // If stderr is closed there is nowhere left to report to.
            let _ = writeln!(io::stderr(), "tethys: {message}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let text = serde_json::to_string_pretty(&document).expect("a JSON value always prints");
    if writeln!(io::stdout(), "{text}").is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::from(status)
}
