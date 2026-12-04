/** The DM the fixture shows: the viewer and Atlas, an agent teammate. */
export const ME = 'macro|wolf@example.test';
export const AGENT = 'macro|atlas-agent@example.test';
export const AGENT_NAME = 'Atlas';
export const CHANNEL_ID = 'dm-atlas';
export const TEAM_ID = 'team-1';
export const COMPUTER_ID = 'computer-1';
export const SCOPE_KEY = `${ME}:session-1:${TEAM_ID}`;

export const params = new URLSearchParams(location.search);
/** `?state=empty`: a brand-new teammate with nothing yet. */
export const EMPTY = params.get('state') === 'empty';
