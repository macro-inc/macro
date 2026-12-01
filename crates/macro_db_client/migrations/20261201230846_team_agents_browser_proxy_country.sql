-- How an agent teammate's browser reaches the web: NULL is directly from its
-- computer; a country code (ISO 3166-1 alpha-2, the team_agents crate's
-- ProxyCountry) is through the residential proxy pool, exiting there.

SET LOCAL lock_timeout = '5s';

ALTER TABLE public.team_agents ADD COLUMN browser_proxy_country TEXT;
