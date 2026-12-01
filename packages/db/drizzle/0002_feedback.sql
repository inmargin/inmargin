CREATE TABLE "feedback" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"workspace_id" text NOT NULL,
	"owner" text NOT NULL,
	"client" text,
	"kind" text NOT NULL,
	"text" text NOT NULL,
	"issue" jsonb NOT NULL,
	"note" text,
	"language" text,
	"app" text,
	"model" text,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE INDEX "feedback_created" ON "feedback" USING btree ("created_at" DESC NULLS LAST);