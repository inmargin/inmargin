-- Read-only: issues whose workspace differs from their sample's (what migration 0003 refuses to start with).
--   psql "$DATABASE_URL" -f scripts/db-audit.sql
-- If any show up, they were written by the old createSample (an id already taken in another workspace): the issue
-- belongs to the workspace that sent it, the sample text to the other. The fix is to delete those issue rows
-- (DELETE FROM sample_issues WHERE id IN (…)), after a backup; never to change either row's workspace_id.
SELECT i.id AS issue, i.workspace_id AS issue_workspace, s.id AS sample, s.workspace_id AS sample_workspace, i.captured_at
FROM sample_issues i JOIN samples s ON s.id = i.sample_id
WHERE s.workspace_id <> i.workspace_id
ORDER BY i.captured_at;
