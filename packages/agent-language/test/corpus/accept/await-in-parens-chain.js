// Chain through an async handle-returning method with parentheses.
await (await macro.documents.byTeamSlug("roadmap")).rename("Roadmap 2027");
