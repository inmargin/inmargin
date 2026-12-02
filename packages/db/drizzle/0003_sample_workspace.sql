-- An issue's key to its sample includes the workspace, so the database refuses an issue pointing at another
-- workspace's sample. Stops here, changing nothing, if such rows exist: list them with
-- scripts/db-audit.sql and decide what to do with them; they are never moved to another workspace.
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM "sample_issues" i JOIN "samples" s ON s."id" = i."sample_id" WHERE s."workspace_id" <> i."workspace_id") THEN
    RAISE EXCEPTION 'sample_issues rows point at another workspace''s sample: see scripts/db-audit.sql';
  END IF;
END $$;
--> statement-breakpoint
ALTER TABLE "samples" ADD CONSTRAINT "samples_workspace_id" UNIQUE("workspace_id","id");--> statement-breakpoint
ALTER TABLE "sample_issues" ADD CONSTRAINT "sample_issues_sample_fk" FOREIGN KEY ("workspace_id","sample_id") REFERENCES "public"."samples"("workspace_id","id") ON DELETE cascade ON UPDATE no action NOT VALID;--> statement-breakpoint
ALTER TABLE "sample_issues" VALIDATE CONSTRAINT "sample_issues_sample_fk";--> statement-breakpoint
ALTER TABLE "sample_issues" DROP CONSTRAINT "sample_issues_sample_id_samples_id_fk";
