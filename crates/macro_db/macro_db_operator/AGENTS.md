# macro_db_operator

Hosted MacroDB access for operator CLIs run with the operator's own AWS
credentials: the database URL from Secrets Manager, a check that it points at
the named RDS instance, the pinned us-east-1 RDS CA bundle, and stderr logging
that drops AWS SDK events.

## Gotchas

- Each CLI names its secret (`macro-db-dev` or `macro-db-prod`, the RDS
  instance name) and passes extra variables to refuse to
  `check_process_overrides`.
- Other operator CLIs still carry their own copies of this code and the PEM;
  move them here when you touch them.
