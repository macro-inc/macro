## Running tests

```bash
just db up

cd crates/notifications/notification_db_client

DATABASE_URL=postgres://user:password@localhost:5432/notificationdb sqlx database setup

cargo t
```
