-- #1042: the till receipts (#1036) in the export, and the keys onto
-- `users` that made the purge of an unverified account fail.
--
-- 1. The export. `account_export_group_ids()` (0019, last replaced by 0033)
-- lists by hand every family-scoped column that names a user, so a
-- person's rows in a group they have left still reach their export.
-- `receipts.uploaded_by` is one more: the function is replaced with one
-- more branch, the rest unchanged. `CREATE OR REPLACE` keeps the
-- function's owner and its grants (0019 revoked PUBLIC and granted the
-- runtime role).
CREATE OR REPLACE FUNCTION account_export_group_ids() RETURNS SETOF UUID
LANGUAGE sql
STABLE
SECURITY DEFINER
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH me AS (
        SELECT NULLIF(current_setting('app.user_id', true), '')::uuid AS id
    )
    SELECT g.id FROM groups g, me WHERE g.created_by = me.id
    UNION SELECT gm.group_id FROM group_members gm, me WHERE gm.user_id = me.id
    UNION SELECT e.group_id FROM events e, me WHERE e.created_by = me.id
    UNION SELECT e.group_id FROM event_assignees ea JOIN events e ON e.id = ea.event_id, me
          WHERE ea.user_id = me.id
    UNION SELECT e.group_id FROM event_attachments a JOIN events e ON e.id = a.event_id, me
          WHERE a.uploaded_by = me.id
    UNION SELECT e.group_id FROM event_occurrence_completions c JOIN events e ON e.id = c.event_id, me
          WHERE c.completed_by = me.id
    UNION SELECT s.group_id FROM stock_items s, me WHERE s.created_by = me.id
    UNION SELECT r.group_id FROM recipes r, me WHERE r.created_by = me.id
    UNION SELECT m.group_id FROM meal_history m, me WHERE m.created_by = me.id
    UNION SELECT rs.group_id FROM recipe_selections rs, me WHERE rs.created_by = me.id
    UNION SELECT gi.group_id FROM grocery_items gi, me WHERE gi.created_by = me.id
    UNION SELECT b.group_id FROM budget_entries b, me WHERE b.created_by = me.id
    UNION SELECT m.group_id FROM messages m, me WHERE m.created_by = me.id
    UNION SELECT r.group_id FROM message_read_state r, me WHERE r.user_id = me.id
    UNION SELECT c.group_id FROM calendar_imports c, me WHERE c.created_by = me.id
    UNION SELECT i.group_id FROM invitations i, me WHERE i.created_by = me.id
    UNION SELECT rc.group_id FROM receipts rc, me WHERE rc.uploaded_by = me.id
$$;

-- 2. The keys onto `users`. The account purge anonymises the `users` row
-- and never deletes it (`jobs::account_purge`), so these keys were given
-- no `ON DELETE`. One pass does delete rows of `users`: the retention
-- purge, for an account whose address was never confirmed, a week after
-- its creation (#834). Such an account that still held a row behind one of
-- these keys failed the `DELETE`, and with it the whole hourly pass.
--
-- The rows the account purge deletes by name as personal (controller's
-- decision of 2026-09-19, #139) now go with the account: the audit
-- entries it is the actor of, the invitations it sent (with the third
-- party's address), its calendar imports (with their feed URL), and its
-- receipts (#1042: the file may show the last digits of a card or a
-- loyalty number; their expenses stay, `budget_entries.receipt_id` dropping
-- to NULL by 0073's key). An invitation it accepted keeps its row, without
-- the account.
--
-- The keys from the content shared with a group (`events`,
-- `event_attachments`, `event_occurrence_completions`, `messages`,
-- `stock_items`, `recipes`, `meal_history`, `recipe_selections`,
-- `grocery_items`, `budget_entries`, `groups`) keep no `ON DELETE`: that
-- content is the family's and outlives its author's account (terms of
-- service, « Vos contenus »), and their columns are `NOT NULL`. The
-- retention purge keeps an account that authored any of it, as it keeps a
-- member (`AccountForRetention::shared_content_author`).
ALTER TABLE audit_log
    DROP CONSTRAINT audit_log_actor_user_id_fkey,
    ADD CONSTRAINT audit_log_actor_user_id_fkey
        FOREIGN KEY (actor_user_id) REFERENCES users(id) ON DELETE CASCADE;
ALTER TABLE invitations
    DROP CONSTRAINT invitations_created_by_fkey,
    ADD CONSTRAINT invitations_created_by_fkey
        FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE,
    DROP CONSTRAINT invitations_consumed_by_fkey,
    ADD CONSTRAINT invitations_consumed_by_fkey
        FOREIGN KEY (consumed_by) REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE calendar_imports
    DROP CONSTRAINT calendar_imports_created_by_fkey,
    ADD CONSTRAINT calendar_imports_created_by_fkey
        FOREIGN KEY (created_by) REFERENCES users(id) ON DELETE CASCADE;
ALTER TABLE receipts
    DROP CONSTRAINT receipts_uploaded_by_fkey,
    ADD CONSTRAINT receipts_uploaded_by_fkey
        FOREIGN KEY (uploaded_by) REFERENCES users(id) ON DELETE CASCADE;
