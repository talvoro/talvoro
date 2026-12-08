-- Each erasure request keeps its own row of an object (offers and onboarding spec §7.17, ADR 0004
-- §7). `20261213000000` made the whole table unique on (organization, key, due time), so a second
-- erasure request that queues an object at the same time as the first lost its row: two
-- candidates erased in one sweep share one time. An erasure's row is now unique per request and
-- key, as the outbox was before scheduled deletions; a standalone intent stays unique per key and
-- due time.

-- The table forces row-level security, so the migration reads every organization's rows under
-- system access, for this transaction only.
SELECT set_config('talvoro.system_access', 'on', true);

-- A request that holds two rows of one key, at two due times, keeps its earliest one; its later
-- rows stay, with their key and due time, as standalone intents, so no deletion is lost. The
-- previous constraint makes every (organization, key, due time) unique, so none of them collides
-- with a standalone intent.
UPDATE object_deletions AS later
SET erasure_request_id = NULL
WHERE later.erasure_request_id IS NOT NULL
  AND EXISTS (
      SELECT 1 FROM object_deletions AS earlier
      WHERE earlier.organization_id = later.organization_id
        AND earlier.erasure_request_id = later.erasure_request_id
        AND earlier.object_key = later.object_key
        AND (earlier.due_at, earlier.created_at, earlier.id)
            < (later.due_at, later.created_at, later.id));

ALTER TABLE object_deletions DROP CONSTRAINT object_deletions_intent_key;

CREATE UNIQUE INDEX object_deletions_request_key ON object_deletions
    (organization_id, erasure_request_id, object_key)
    WHERE erasure_request_id IS NOT NULL;
CREATE UNIQUE INDEX object_deletions_intent_key ON object_deletions
    (organization_id, object_key, due_at)
    WHERE erasure_request_id IS NULL;

-- The request index covers an erasure job's reads.
DROP INDEX object_deletions_request_idx;

SELECT set_config('talvoro.system_access', 'off', true);
