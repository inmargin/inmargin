ALTER TABLE "sample_issues" ADD COLUMN "language" text;--> statement-breakpoint
ALTER TABLE "samples" ADD COLUMN "language" text;--> statement-breakpoint
CREATE INDEX "sample_issues_workspace_language" ON "sample_issues" USING btree ("workspace_id","language");