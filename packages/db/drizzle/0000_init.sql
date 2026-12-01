CREATE TABLE "sample_issues" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"workspace_id" text NOT NULL,
	"sample_id" uuid NOT NULL,
	"start" integer NOT NULL,
	"end" integer NOT NULL,
	"original" text NOT NULL,
	"fix" text NOT NULL,
	"category" text NOT NULL,
	"severity" text NOT NULL,
	"hint" text NOT NULL,
	"explanation" text NOT NULL,
	"action" text NOT NULL,
	"pattern_key" text NOT NULL,
	"captured_at" timestamp with time zone NOT NULL
);
--> statement-breakpoint
CREATE TABLE "samples" (
	"id" uuid PRIMARY KEY NOT NULL,
	"workspace_id" text NOT NULL,
	"owner" text NOT NULL,
	"client" text,
	"text" text NOT NULL,
	"original" text,
	"app" text,
	"source" text NOT NULL,
	"words" integer NOT NULL,
	"captured_at" timestamp with time zone NOT NULL,
	"checked_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "sample_issues" ADD CONSTRAINT "sample_issues_sample_id_samples_id_fk" FOREIGN KEY ("sample_id") REFERENCES "public"."samples"("id") ON DELETE cascade ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "sample_issues_sample" ON "sample_issues" USING btree ("sample_id");--> statement-breakpoint
CREATE INDEX "sample_issues_workspace_captured" ON "sample_issues" USING btree ("workspace_id","captured_at" DESC NULLS LAST,"id" DESC NULLS LAST);--> statement-breakpoint
CREATE INDEX "sample_issues_workspace_pattern" ON "sample_issues" USING btree ("workspace_id","pattern_key");--> statement-breakpoint
CREATE INDEX "samples_workspace_captured" ON "samples" USING btree ("workspace_id","captured_at" DESC NULLS LAST,"id" DESC NULLS LAST);