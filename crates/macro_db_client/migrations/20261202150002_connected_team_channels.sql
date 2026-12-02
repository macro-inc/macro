SET LOCAL lock_timeout = '5s';

-- Teams connected to a channel shared by several teams. Members of each
-- connected team join the channel when they join the team and leave it when
-- they leave the team. A connected channel is private, so it never carries
-- comms_channels.team_id.
-- Deleting the channel removes its connections. Deleting a team removes only
-- its connection: the channel stays with the other teams, and the deleted
-- team's former members stay in it until someone removes them.
CREATE TABLE comms_channel_connected_teams (
    channel_id uuid NOT NULL REFERENCES comms_channels(id) ON DELETE CASCADE,
    team_id uuid NOT NULL REFERENCES team(id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (channel_id, team_id)
);

-- A team join or leave finds the team's connected channels.
CREATE INDEX comms_channel_connected_teams_team_id
    ON comms_channel_connected_teams (team_id);
