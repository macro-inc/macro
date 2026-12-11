-- Folders ("Project" rows) nest at most 100 deep, a root folder being depth 1
-- (folder_core::models::MAX_FOLDER_DEPTH says the same). Every walk up or down
-- the tree costs its depth, so the limit bounds them all, and it is enforced
-- here so that no writer of "parentId" can skip it.
--
-- A new folder may not sit deeper than the limit. A move may not leave any
-- folder of the moved subtree deeper than the limit, unless the move takes
-- the subtree no deeper than it was: a tree already deeper than the limit can
-- still be read, renamed, trashed, restored and moved up or to the root.
-- A move into the folder's own subtree is refused too.
--
-- Concurrent moves serialize on the team-share guard their callers hold, so
-- each one reads the others' committed result. A folder created while its
-- tree moves can end at most one level past the limit (an uploaded tree, its
-- own height).
--
-- Trashed folders count: restoring one returns it to its place in the tree.
-- Like other "Project" triggers this one runs at any search_path, so it
-- names its objects with their schema.
CREATE OR REPLACE FUNCTION public.project_check_nesting() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    max_depth CONSTANT integer := 100;
    -- Past this many steps a walk up is in a cycle stored before this check.
    max_walk CONSTANT integer := 10000;
    parent_depth integer := 0;
    step text := NEW."parentId";
    subtree_height integer := 1;
    frontier text[] := ARRAY[NEW.id];
    new_step text;
    old_step text;
BEGIN
    -- The new parent's depth, counted no further than one past the limit.
    WHILE step IS NOT NULL AND parent_depth <= max_depth LOOP
        IF step = NEW.id THEN
            RAISE EXCEPTION 'a folder cannot be moved into its own subfolder'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'project_parent_cycle';
        END IF;
        parent_depth := parent_depth + 1;
        SELECT p."parentId" INTO step FROM public."Project" p WHERE p.id = step;
    END LOOP;

    IF TG_OP = 'INSERT' THEN
        IF parent_depth + 1 > max_depth THEN
            RAISE EXCEPTION 'folders can be nested at most % deep', max_depth
                USING ERRCODE = 'check_violation', CONSTRAINT = 'project_nesting_depth';
        END IF;
        RETURN NEW;
    END IF;

    -- The moved folder's subtree, a level at a time, only as far as the limit.
    WHILE parent_depth + subtree_height <= max_depth LOOP
        frontier := ARRAY(SELECT p.id FROM public."Project" p WHERE p."parentId" = ANY(frontier));
        EXIT WHEN cardinality(frontier) = 0;
        subtree_height := subtree_height + 1;
    END LOOP;
    IF parent_depth + subtree_height <= max_depth THEN
        RETURN NEW;
    END IF;

    -- Too deep: allowed only if the new parent is no deeper than the old one.
    -- Walking both chains up together costs the shallower of the two.
    new_step := NEW."parentId";
    old_step := OLD."parentId";
    FOR i IN 1..max_walk LOOP
        IF new_step IS NULL THEN
            RETURN NEW;
        END IF;
        EXIT WHEN old_step IS NULL;
        IF new_step = NEW.id THEN
            RAISE EXCEPTION 'a folder cannot be moved into its own subfolder'
                USING ERRCODE = 'check_violation', CONSTRAINT = 'project_parent_cycle';
        END IF;
        SELECT p."parentId" INTO new_step FROM public."Project" p WHERE p.id = new_step;
        SELECT p."parentId" INTO old_step FROM public."Project" p WHERE p.id = old_step;
    END LOOP;
    RAISE EXCEPTION 'folders can be nested at most % deep', max_depth
        USING ERRCODE = 'check_violation', CONSTRAINT = 'project_nesting_depth';
END;
$$;

SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS project_check_nesting_insert ON public."Project";
CREATE TRIGGER project_check_nesting_insert
    BEFORE INSERT ON public."Project"
    FOR EACH ROW
    WHEN (NEW."parentId" IS NOT NULL)
    EXECUTE FUNCTION public.project_check_nesting();

DROP TRIGGER IF EXISTS project_check_nesting_move ON public."Project";
CREATE TRIGGER project_check_nesting_move
    BEFORE UPDATE OF "parentId" ON public."Project"
    FOR EACH ROW
    WHEN (NEW."parentId" IS NOT NULL AND NEW."parentId" IS DISTINCT FROM OLD."parentId")
    EXECUTE FUNCTION public.project_check_nesting();
