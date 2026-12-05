# Macro DB Client

This crate handles all database queries for Macro DB.

## Testing

**Prerequisite** Ensure you have your local macrodb running in docker before attempting to run tests.
Also, ensure you have populated your local macrodb with all necessary tables via prisma.

To ensure your local macrodb is up to date you can run the following:

```bash
just setup_macrodb
```

To test, you must first run `just prepare_db` in the `macro_db_client` directory.
Then you can run `cargo test` to run the tests.

## Task Status queries

- `property_definitions.is_status` marks immutable single-select string status definitions without changing the wire data type. `property_options.status_category` holds generic semantics; the metadata trigger looks up the definition only when a category is supplied. `status_option_id` decodes valid single selections once, and `status_category`/`status_category_from_value` enforce expected-definition ownership. Preserve unknown and malformed values as unresolved.
- Read history/pin task facts once in their membership CTE; keep subtype/property lookups behind lateral `OFFSET 0` fences and resolve categories only for distinct status values and IDs.
