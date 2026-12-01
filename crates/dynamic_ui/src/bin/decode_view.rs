//! Check a view the way every host does before it is drawn: read its JSON
//! from stdin, print `ok`, or the problem a model would be told, and exit
//! non-zero. For evals and hand-written fixtures.
//!
//! ```text
//! echo '{"widgets":[{"type":"md","markdown":"Hi"}]}' \
//!   | cargo run -q -p dynamic_ui --features cli --bin decode_view -- --offer generative-ui
//! ```

use clap::{Parser, ValueEnum};
use dynamic_ui::{Offer, decode_offered_view};
use std::io::Read;
use std::process::ExitCode;

/// Decode a view from stdin.
#[derive(Parser)]
struct Args {
    /// The widgets the model was told about, which a problem names.
    #[arg(long, value_enum, default_value = "generative-ui")]
    offer: OfferArg,
}

#[derive(Clone, Copy, ValueEnum)]
enum OfferArg {
    Views,
    GenerativeUi,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let offer = match args.offer {
        OfferArg::Views => Offer::Views,
        OfferArg::GenerativeUi => Offer::GenerativeUi,
    };
    let mut input = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut input) {
        eprintln!("could not read stdin: {error}");
        return ExitCode::from(2);
    }
    let problem = match serde_json::from_str(&input) {
        Ok(view) => decode_offered_view(&view, offer).err(),
        Err(_) => Some("the input is not JSON".to_owned()),
    };
    match problem {
        None => {
            println!("ok");
            ExitCode::SUCCESS
        }
        Some(problem) => {
            println!("{problem}");
            ExitCode::FAILURE
        }
    }
}
