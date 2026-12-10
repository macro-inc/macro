// Create a canvas with a three-step launch flow and look at the result.
export async function main({ macro }: CodeContext) {
  const doc = await macro.documents.createCanvas({ name: 'Launch flow' });
  const canvas = doc.canvas();
  await canvas.edit('Draw three boxes left to right: Plan, Build, Ship, joined by arrows.');
  const image = await canvas.render();
  return { data: { id: doc.id, url: canvas.webUrl() }, images: [image] };
}
