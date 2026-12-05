// Give Dana view access to the spec.
export async function main({ macro }: CodeContext) {
  const [dana] = await macro.users.search('Dana');
  if (!dana) {
    return { data: { shared: false, reason: 'No user matches "Dana".' } };
  }
  const spec = macro.documents.byId('d-spec');
  await spec.access.grant(dana, 'view');
  return { data: { shared: true, sharedWith: await dana.name(), url: spec.webUrl() } };
}
