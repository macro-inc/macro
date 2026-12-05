# language_detection

Conservative detection of persisted message language at canonical content writes.
Uses all languages in lingua 1.8.0 at high accuracy; never guesses script or region.
Returns ISO 639-1 codes or `None` for short, ambiguous, or nonlinguistic input.

Detection samples at most 4,096 Unicode scalars. Inputs with fewer than 10 letters
remain unknown; 10–19 letters require a 0.95 score and 0.30 margin, and longer
inputs require a 0.60 score and 0.20 margin. Scores are detector rankings, not
calibrated probabilities. Use Lingua for short-prose accuracy rather than the
smaller, less conservative whatlang detector.

## Checks

- Run `cargo check -p language_detection` and existing channel/email ingestion tests.
- Keep probe programs outside the repository; do not add dedicated test files.
