# jev_classifier_core

The domain: models, ports and services. No I/O. Family guide: [`jev_classifier`](../AGENTS.md).

## Map

- `batch_decisions`: Named decisions over more than 32 questions: one admitted, metered `DecisionService::decide` per 32 question…
- `batches`: Asking more questions than one decision takes: split into requests of at most `MAX_QUESTIONS`, run concurren…
- `decisions`: Bounded, admitted named decisions for a trusted originating user.
- `models`: Value objects for yes/no classification.
- `ports`: Ports: the use case exposed to callers and the capability it needs.
- `service`: The metered classification use case.
