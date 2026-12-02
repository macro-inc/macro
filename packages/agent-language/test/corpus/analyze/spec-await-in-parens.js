// calls: Document.rename, documents.byTeamSlug
await (await macro.documents.byTeamSlug("roadmap")).rename("Roadmap 2027");
