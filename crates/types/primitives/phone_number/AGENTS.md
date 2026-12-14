# Phone numbers

Normalize explicitly international numbers without inferring a country or checking
whether a line exists. Preserve every digit, including zeros in parentheses;
callers supply country codes and omit national trunk prefixes. Extensions are
refused. Keep this primitive free of I/O and never put submitted values in errors.

`PhoneNumber::is_valid` is the web phone field's rule: libphonenumber-js's
`isValid()` ported in `numbering_plans.rs` over a copy of its
`metadata.min.json`. Keep the port step for step with the JavaScript it names,
and on a libphonenumber-js bump copy the new file and its version into
`Cargo.toml` (`checks/checks/python/phone_metadata_version.py` fails until
then). Callers check new input with it; stored numbers stay readable whatever it
says.

## Checks

- `just rust-test -p phone_number --all-features`
