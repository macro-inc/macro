# attention_feed_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`attention_feed`](../AGENTS.md).

## Map

- `mail`: Email archive through the email domain service.
- `notifications`: Notifications through the notification domain's reader service.
- `signals`: Cross-session change signals over the user-addressed Soup realtime topic.
- `soup`: Candidates from the Soup service's attention query.
- `triggers`: Feed triggers from the notification, activity and Soup realtime streams a viewer already receives.
