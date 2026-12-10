//! Generated programs (in the language by construction) must be accepted;
//! one-step mutations of them may be accepted or refused, with every
//! diagnostic inside the input and time linear in its length.
#![no_main]

use agent_language::generate::{GeneratedSource, MutatedSource};
use agent_language::parse;
use agent_language_fuzz::{check_diagnostics, on_small_stack, rendered, timed};
use arbitrary::Arbitrary;

#[derive(Debug)]
enum Input {
    Generated(GeneratedSource),
    Mutated(MutatedSource),
}

impl<'a> Arbitrary<'a> for Input {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        if u.arbitrary::<bool>()? {
            Ok(Input::Mutated(MutatedSource::arbitrary(u)?))
        } else {
            Ok(Input::Generated(GeneratedSource::arbitrary(u)?))
        }
    }
}

libfuzzer_sys::fuzz_target!(|input: Input| {
    on_small_stack(|| match &input {
        Input::Generated(GeneratedSource(src)) => {
            if let Err(diagnostics) = timed("parse", src, || parse(src)) {
                check_diagnostics(src, &diagnostics, "parse");
                panic!(
                    "a generated program was refused:\n----\n{src}\n----\n{}",
                    rendered(src, &diagnostics)
                );
            }
        }
        Input::Mutated(MutatedSource { src, mutation }) => {
            if let Err(diagnostics) = timed("parse", src, || parse(src)) {
                check_diagnostics(src, &diagnostics, &format!("parse after {mutation:?}"));
            }
        }
    });
});
