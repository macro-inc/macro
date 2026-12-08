-- Ready rows survive member removal so administrators can see short-lived joins.
CREATE TABLE team_join_notification_outbox (
    id uuid PRIMARY KEY,
    team_id uuid NOT NULL,
    member_id text NOT NULL,
    method text NOT NULL CHECK (method IN ('invite_accepted', 'domain_auto_join', 'invite_link', 'team_agent')),
    traceparent text,
    confirmed boolean NOT NULL DEFAULT false,
    available_at timestamptz NOT NULL DEFAULT (now() + interval '5 minutes'),
    created_at timestamptz NOT NULL DEFAULT now(),
    lease_id uuid
);

CREATE INDEX team_join_notification_outbox_due_idx
    ON team_join_notification_outbox (available_at, id);
