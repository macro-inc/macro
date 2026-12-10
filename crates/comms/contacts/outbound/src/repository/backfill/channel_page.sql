-- One page of channels in id order. The first page starts after the nil
-- uuid, so no nullable cursor turns the bound into a filter.
SELECT
    c.id,
    c.channel_type::text AS "channel_type!"
FROM comms_channels c
WHERE c.id > $1
ORDER BY c.id
LIMIT $2
