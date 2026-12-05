/** The viewer and the team's agent teammates the fixture lists. */
export const ME = 'macro|viewer@example.test';
export const TEAM_ID = 'team-1';
export const params = new URLSearchParams(location.search);

export const agentId = (name: string) =>
  `macro|${name.toLowerCase()}-agent@example.test`;

/** Minutes ago, as an ISO instant. */
export const ago = (minutes: number) =>
  new Date(Date.now() - minutes * 60_000).toISOString();
