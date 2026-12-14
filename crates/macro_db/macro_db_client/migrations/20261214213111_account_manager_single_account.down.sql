SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS team_agents_single_account ON public.team_agents;
DROP FUNCTION IF EXISTS team_agents_enforce_single_account();
DROP TRIGGER IF EXISTS account_manager_grants_single_account ON public.account_manager_grants;
DROP FUNCTION IF EXISTS account_manager_grants_enforce_single_account();
DROP TABLE IF EXISTS public.account_manager_setting_events;
ALTER TABLE public.team_agents DROP COLUMN IF EXISTS multiple_account_management;
