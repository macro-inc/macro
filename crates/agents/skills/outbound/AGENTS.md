# skills_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`skills`](../AGENTS.md).

## Map

- `document_skill_reader`: Skill document capabilities backed by the owning document and access services.
- `search_service_searcher`: Outbound adapter implementing `SkillSearcher` via the search service.
- `soup_skill_lister`: Outbound adapter implementing `SkillLister` via the soup service.
