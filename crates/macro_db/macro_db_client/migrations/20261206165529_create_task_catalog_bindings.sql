SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

-- Controller IDs intentionally outlive User/team rows for surviving bound tasks.
CREATE TABLE task_catalog_bindings (
    document_id TEXT PRIMARY KEY REFERENCES "Document"(id) ON DELETE CASCADE,
    scope_kind TEXT NOT NULL CHECK (scope_kind IN ('personal', 'team', 'system')),
    user_id TEXT,
    team_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT task_catalog_binding_shape CHECK (
        (scope_kind = 'personal' AND user_id IS NOT NULL)
        OR (scope_kind = 'team' AND user_id IS NULL AND team_id IS NOT NULL)
        OR (scope_kind = 'system' AND user_id IS NULL AND team_id IS NULL)
    )
);
CREATE INDEX task_catalog_bindings_user_idx ON task_catalog_bindings (user_id)
    WHERE user_id IS NOT NULL;
CREATE INDEX task_catalog_bindings_team_idx ON task_catalog_bindings (team_id)
    WHERE team_id IS NOT NULL;

CREATE TABLE task_catalog_binding_backfill (
    singleton BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (singleton),
    after_id TEXT,
    rows_processed BIGINT NOT NULL DEFAULT 0 CHECK (rows_processed >= 0),
    bindings_created BIGINT NOT NULL DEFAULT 0 CHECK (bindings_created >= 0),
    completed_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
INSERT INTO task_catalog_binding_backfill (singleton) VALUES (TRUE);

-- This classifier is for creation/backfill only. Runtime readers use the binding.
-- Non-UUID legacy identifiers remain system-bound rather than breaking old writers.
CREATE FUNCTION public.initial_task_catalog_scope(task_document_id TEXT)
RETURNS TABLE (scope_kind TEXT, user_id TEXT, team_id UUID)
LANGUAGE sql STABLE PARALLEL SAFE
AS $$
    SELECT
        CASE
            WHEN facts.owner_team_id IS NOT NULL
                AND (facts.has_team_level_access OR facts.owner_user_id IS NULL)
                THEN 'team'
            WHEN facts.owner_user_id IS NOT NULL THEN 'personal'
            ELSE 'system'
        END,
        CASE
            WHEN facts.owner_team_id IS NOT NULL
                AND (facts.has_team_level_access OR facts.owner_user_id IS NULL)
                THEN NULL::TEXT
            ELSE facts.owner_user_id
        END,
        facts.owner_team_id
    FROM "Document" document
    JOIN document_sub_type subtype ON subtype.document_id = document.id
        AND subtype.sub_type = 'task'
    LEFT JOIN LATERAL public.resolve_task_access_scope(
        CASE WHEN document.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
            THEN document.id::UUID
        END
    ) facts ON TRUE
    WHERE document.id = task_document_id
$$;

CREATE FUNCTION public.bind_task_catalog(task_document_id TEXT)
RETURNS BOOLEAN LANGUAGE plpgsql
AS $$
DECLARE
    inserted_count INTEGER;
BEGIN
    IF EXISTS (SELECT 1 FROM task_catalog_bindings WHERE document_id = task_document_id) THEN
        RETURN FALSE;
    END IF;
    INSERT INTO task_catalog_bindings (document_id, scope_kind, user_id, team_id)
    SELECT task_document_id, scope.scope_kind, scope.user_id, scope.team_id
    FROM public.initial_task_catalog_scope(task_document_id) scope
    ON CONFLICT (document_id) DO NOTHING;
    GET DIAGNOSTICS inserted_count = ROW_COUNT;
    RETURN inserted_count = 1;
END;
$$;

CREATE FUNCTION public.capture_task_catalog_binding()
RETURNS TRIGGER LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM public.bind_task_catalog(NEW.document_id);
    RETURN NEW;
END;
$$;

-- Old writers need not know the new table. Capture their final creation state.
-- New writers call bind_task_catalog after initial grants and before Status admission.
CREATE CONSTRAINT TRIGGER capture_task_catalog_binding_at_commit
AFTER INSERT OR UPDATE ON document_sub_type
DEFERRABLE INITIALLY DEFERRED
FOR EACH ROW WHEN (NEW.sub_type = 'task')
EXECUTE FUNCTION public.capture_task_catalog_binding();

CREATE FUNCTION public.guard_task_catalog_binding()
RETURNS TRIGGER LANGUAGE plpgsql
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF EXISTS (SELECT 1 FROM "Document" WHERE id = OLD.document_id) THEN
            RAISE EXCEPTION 'task catalog binding is immutable'
                USING ERRCODE = '23514', CONSTRAINT = 'task_catalog_binding_immutable';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW IS DISTINCT FROM OLD THEN
        RAISE EXCEPTION 'task catalog binding is immutable'
            USING ERRCODE = '23514', CONSTRAINT = 'task_catalog_binding_immutable';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard_task_catalog_binding
BEFORE UPDATE OR DELETE ON task_catalog_bindings
FOR EACH ROW EXECUTE FUNCTION public.guard_task_catalog_binding();

CREATE FUNCTION public.resolve_task_policy_scope(task_id UUID)
RETURNS TABLE (
    scope_kind TEXT,
    scope_user_id TEXT,
    scope_team_id UUID,
    option_team_id UUID
)
LANGUAGE sql STABLE PARALLEL SAFE
AS $$
    SELECT binding.scope_kind, binding.user_id,
        CASE WHEN binding.scope_kind = 'team' THEN binding.team_id END,
        CASE WHEN binding.scope_kind = 'personal' THEN binding.team_id END
    FROM task_catalog_bindings binding
    JOIN document_sub_type subtype ON subtype.document_id = binding.document_id
        AND subtype.sub_type = 'task'
    WHERE binding.document_id = task_id::TEXT
$$;
COMMENT ON FUNCTION public.resolve_task_policy_scope(UUID) IS
    'Read-only immutable task catalog/controller lookup; never derives scope from current sharing or membership.';

-- Run each capped page in its own transaction with a caller-set statement timeout.
-- The separate partial index migration must finish before this backfill runs.
CREATE FUNCTION public.advance_task_catalog_binding_backfill(batch_size INTEGER)
RETURNS TABLE (
    after_id TEXT,
    rows_processed BIGINT,
    bindings_created BIGINT,
    completed_at TIMESTAMPTZ
)
LANGUAGE plpgsql
AS $$
DECLARE
    progress task_catalog_binding_backfill%ROWTYPE;
    next_id TEXT;
    scanned_count BIGINT;
    inserted_count BIGINT;
BEGIN
    IF batch_size IS NULL OR batch_size < 1 OR batch_size > 1000 THEN
        RAISE EXCEPTION 'task binding batch size must be between 1 and 1000'
            USING ERRCODE = '22023';
    END IF;
    SELECT * INTO STRICT progress FROM task_catalog_binding_backfill
    WHERE singleton FOR UPDATE;
    IF progress.completed_at IS NOT NULL THEN
        RETURN QUERY SELECT progress.after_id, progress.rows_processed,
            progress.bindings_created, progress.completed_at;
        RETURN;
    END IF;

    WITH page AS MATERIALIZED (
        SELECT document_id FROM document_sub_type
        WHERE sub_type = 'task' AND document_id > COALESCE(progress.after_id, '')
        ORDER BY document_id LIMIT batch_size
    ), inserted AS (
        INSERT INTO task_catalog_bindings (document_id, scope_kind, user_id, team_id)
        SELECT page.document_id, scope.scope_kind, scope.user_id, scope.team_id
        FROM page
        CROSS JOIN LATERAL public.initial_task_catalog_scope(page.document_id) scope
        ON CONFLICT (document_id) DO NOTHING
        RETURNING document_id
    )
    SELECT max(page.document_id), count(*), (SELECT count(*) FROM inserted)
    INTO next_id, scanned_count, inserted_count
    FROM page;

    UPDATE task_catalog_binding_backfill state
    SET after_id = COALESCE(next_id, state.after_id),
        rows_processed = state.rows_processed + scanned_count,
        bindings_created = state.bindings_created + inserted_count,
        completed_at = CASE WHEN scanned_count = 0 THEN now() ELSE state.completed_at END,
        updated_at = now()
    WHERE singleton
    RETURNING state.* INTO progress;
    RETURN QUERY SELECT progress.after_id, progress.rows_processed,
        progress.bindings_created, progress.completed_at;
END;
$$;
