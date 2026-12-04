# email_api_client_outbound

Part of the Email feature: the Gmail and Outlook (Microsoft Graph) adapters for the ports in `crates/email/email_api_client/core`, and the Redis admission gate every Graph request passes. Family guide: [`email_api_client`](../AGENTS.md).

## Map

- `gmail`: Gmail outbound adapter implementation.
- `outlook`: Microsoft Graph outbound adapter implementation.
- `microsoft_gate`: Cross-service Microsoft request admission.

Details: [README.md](README.md).
