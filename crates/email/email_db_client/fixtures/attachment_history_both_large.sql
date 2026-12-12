-- Exercise the release layout without the composite contact/message index.
DROP INDEX IF EXISTS idx_email_message_recipients_contact_id_message_id;
CREATE INDEX IF NOT EXISTS idx_email_message_recipients_contact_id ON email_message_recipients (contact_id);

-- Put sent and incoming history in a separate thread. Only incoming messages
-- went to the target participant, so the attachment must stay unclaimed.
UPDATE email_messages SET is_sent=false WHERE provider_id='provider-msg-501';
INSERT INTO email_messages(id, thread_id, link_id, provider_id, is_sent)
SELECT ('20000000-0000-0000-0000-' || lpad(to_hex(n),12,'0'))::uuid,
       m.thread_id, m.link_id, 'layout-history-' || n, n > 8192
FROM email_messages m CROSS JOIN generate_series(1,20480) n
WHERE m.provider_id='provider-msg-501';
INSERT INTO email_message_recipients(message_id,contact_id,recipient_type)
SELECT m.id, '00000000-0000-0000-0000-0000000c0003', 'TO'
FROM email_messages m WHERE m.provider_id LIKE 'layout-history-%' AND NOT m.is_sent
ORDER BY m.id;
-- Populate the sent side with other contacts, as on a mailbox with fanout.
INSERT INTO email_contacts(id, link_id, email_address)
SELECT ('30000000-0000-0000-0000-' || lpad(to_hex(n),12,'0'))::uuid,
       '00000000-0000-0000-0000-00000000001a', 'recipient-' || n || '@example.test'
FROM generate_series(0,255) n;
INSERT INTO email_message_recipients(message_id,contact_id,recipient_type)
SELECT ('20000000-0000-0000-0000-' || lpad(to_hex(n),12,'0'))::uuid,
       ('30000000-0000-0000-0000-' || lpad(to_hex(n % 256),12,'0'))::uuid, 'TO'
FROM generate_series(8193,20480) n;
ANALYZE email_messages;
ANALYZE email_message_recipients;
