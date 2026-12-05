```typescript
// Gather evidence about the launch decision from two searches run together.
export async function main({ macro }: CodeContext) {
  const queries = ['launch decision', 'release readiness'];
  const outcomes = await Promise.all(queries.map(async (query) => {
    const evidence = [];
    let stoppedEarly = false;
    try {
      for await (const result of macro.search.all(query, { searchOn: 'content' })) {
        if (evidence.length === 5) {
          stoppedEarly = true;
          break;
        }
        evidence.push({
          type: result.type,
          id: result.entity.id,
          text: result.type === 'document' ? (await result.entity.content()).slice(0, 3000) : null,
        });
      }
      return { query, evidence, stoppedEarly, error: null };
    } catch (error) {
      return { query, evidence, stoppedEarly, error: String(error) };
    }
  }));
  return { data: outcomes };
}
```
