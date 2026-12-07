## Running tests

```bash
just db up

cd crates/email/email_db_client

DATABASE_URL=postgres://user:password@localhost:5432/emaildb sqlx database setup

cargo t
```
