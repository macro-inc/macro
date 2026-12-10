// Find items about "pricing" and read the start of the documents among them.
export async function main({ macro }: CodeContext) {
  const found = [];
  for await (const hit of macro.search.all('pricing', { maxItems: 8 })) {
    const item = { type: hit.type, id: hit.entity.id, url: hit.entity.webUrl(), excerpt: '' };
    if (hit.type === 'document') {
      item.excerpt = (await hit.entity.content()).slice(0, 400);
    }
    found.push(item);
  }
  return { data: { found } };
}
