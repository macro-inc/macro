# Phone numbers

Normalize explicitly international numbers without inferring a country or checking
whether a line exists. Preserve every digit, including zeros in parentheses;
callers supply country codes and omit national trunk prefixes. Extensions are
refused. Keep this primitive free of I/O and never put submitted values in errors.

## Checks

- `cargo test -p phone_number --all-features`
