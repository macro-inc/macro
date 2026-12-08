# crates/comms/whatsapp

WhatsApp linked devices, the WhatsApp provider of external chats: the
`whatsmeow` protocol port with its protobufs and Signal session code, the
linked-device domain (`whatsapp_linked`) and its Postgres store. The fake server
and end-to-end tests are in `crates/testing`.

Crates: [`whatsapp_linked`](whatsapp_linked/AGENTS.md), [`whatsapp_store_pg`](whatsapp_store_pg/AGENTS.md), [`whatsmeow`](whatsmeow/AGENTS.md), [`whatsmeow_proto`](whatsmeow_proto/AGENTS.md), [`whatsmeow_signal`](whatsmeow_signal/AGENTS.md).

Group notes and the full crate table: [`../README.md`](../README.md).
