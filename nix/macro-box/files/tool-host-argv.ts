// Prints, as JSON, the argv prefix the runtime starts its tool host under
// (a Pi brain's bash, read, write and edit), from the agent unit's
// environment and through the runtime's own code: the VM test runs commands
// under exactly what the agent would.
// Usage: bun tool-host-argv.ts <@macro-inc/teammate directory> <environment.json>
const [teammate, environmentFile] = process.argv.slice(2);
if (teammate === undefined || environmentFile === undefined)
  throw new Error('usage: tool-host-argv.ts <teammate> <environment.json>');
const { startup } = await import(`${teammate}/behavior/context/startup.ts`);
const started = startup({
  ...JSON.parse(await Bun.file(environmentFile).text()),
  // systemd sets it when the unit loads its credentials.
  CREDENTIALS_DIRECTORY: '/run/credentials/macro-agent.service',
});
if (started.kind !== 'configured') throw new Error(started.message);
console.log(JSON.stringify(started.value.toolSandbox));
