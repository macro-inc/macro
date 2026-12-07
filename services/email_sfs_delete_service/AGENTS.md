# email_sfs_delete_handler

A daily EventBridge Lambda that finds orphaned static file service (SFS) email
attachments and enqueues delete messages; the SFS delete worker in
`email_service` (`src/pubsub/sfs_deleter`) deletes the files and rows.
Check: `cargo nextest run -p email_sfs_delete_handler --all-features -j 8`.

- Preserve query order and sequential sends: query errors become an empty
  batch, queue errors don't stop later sends, and the Lambda returns success.
