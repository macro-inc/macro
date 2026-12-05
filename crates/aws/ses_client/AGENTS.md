# ses_client

Outbound email for `authentication_service`: SES in dev and prod, local SMTP
(Mailpit) when `SMTP_HOST` is set. A new kind of email builds its HTML and
calls `Ses::send_email`; don't add a transport branch per email kind.

- `#[cfg(test)] pub use MockSesClient as Ses`: tests always get the mock, so
  the real `SesClient` can't be exercised under `cargo test`.
- The local SMTP transport is plaintext (`builder_dangerous`): never route
  through it outside local dev.
