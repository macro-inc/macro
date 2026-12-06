# IMAP protocol lab

Real Dovecot IMAP/submission, optional Stalwart interoperability, and Mailpit capture for the IMAP engine's tests.
All published ports bind loopback. Each username gets its own Dovecot mail home.

## Checks

- `bash docker/imap-lab/prepare.sh`
- `docker compose -p macro-imap-lab -f docker/imap-lab/compose.yaml config --quiet`
- Exercise implicit TLS and STARTTLS with the generated CA; never disable certificate verification.
- `IMAP_LAB_REQUIRED=true python3 -m unittest discover -s docker/imap-lab -p test_control.py`
  checks the oracle, including two real TLS clients moving a UID between SEARCH
  and FETCH. Start the owned Dovecot lab first.

## Gotchas

- Generated keys are local disposable test fixtures and stay ignored.
- Only stop the Compose project started for this task; other stacks are shared.
- Dovecot's rootless internal listeners use 31143, 31993, 31587 and 31465.
- Fixed host ports stay below 20000: clear of the local stack windows, and of
  the ephemeral range (`checks/checks/python/compose_host_ports.py` enforces).
- The independent oracle confirms a missing UID with SEARCH and restarts its
  entire scan, bounded by one ten-second deadline. It never publishes a partial
  scan; the API scenario still requires the message exactly once in Archive.

## Second server

After preparing the CA, `python3 docker/imap-lab/stalwart.py` starts the
optional pinned Stalwart profile; its ports, hostname and synthetic users are in
the [engine architecture](../../docs/architecture/imap-engine.md#protocol-lab).

## Full API scenarios

`bash docker/imap-lab/start.sh` prepares trusted TLS, starts Dovecot, Mailpit
and the local KMS emulator, and provisions the disposable credential key alias.
The email E2E workflow calls it before the IMAP scenarios; the harness's AWS
endpoint forwards the email processes' KMS calls to this emulator. For isolated local
queue infrastructure, start the `e2e` Compose profile: SQS uses loopback 16924
and Kafka advertises loopback 16992. Existing local Postgres and Redis can be
shared because the harness allocates a separate database and Redis lease.

## SMTP bytes and blind recipients

Dovecot records native relay transcripts under the ignored `generated/relay-rawlog`
bind mount. `control.py` reads them through Docker, removes the rawlog timestamp
prefixes and extracts SMTP DATA for an exact subject. Use this oracle to assert
Bcc absence: Mailpit 1.20.7 intentionally prepends a synthesized Bcc header for
envelope recipients absent from To/Cc before storing its displayed raw MIME.
Mailpit remains the delivery and envelope oracle. These transcripts contain only
disposable lab traffic and must never be enabled in deployed environments.
