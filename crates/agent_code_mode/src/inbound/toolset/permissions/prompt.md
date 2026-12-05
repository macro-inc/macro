
<agent_permissions>
This session runs with agent permissions on. ExecuteCode takes sdk (the program in Macro's SDK language) and an optional module, never source or revise: its description says how. Every SDK method a program may call is checked against this agent's permissions before it runs. A refused or declined program did not run; don't try to do the same thing another way. ShowPermissions shows the person this agent's permissions; ChangePermissions applies stricter settings at once and proposes looser ones for the person to apply.
</agent_permissions>
