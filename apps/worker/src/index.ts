// Background work, off the request path. A sample sent without issues (the writer sent it before a check came back,
// or a client that doesn't check) is checked here, and its issues join the memory.
import * as checker from "@inmargin/checker";
import { connect } from "@inmargin/db";
import { Queue, Worker } from "bullmq";
import IORedis from "ioredis";
import { checkSample, type Job } from "./check";
import * as measure from "./measure";
import * as team from "./team";

const env = (k: string, d?: string) => process.env[k] ?? d ?? (() => { throw new Error(`${k} is not set`); })();
const db = connect(env("DATABASE_URL"));
const connection = new IORedis(env("REDIS_URL", "redis://localhost:41721"), { maxRetriesPerRequest: null });
const NATIVE = process.env.DEFAULT_NATIVE_LANGUAGE;

new Worker<Job>("samples", (job) => checkSample(db, job.data, checker.check, NATIVE), { connection, concurrency: 4 });

// How many people sign up, write and come back, when the server measures it (measure.ts). Off by default.
const measuring = measure.config(process.env);
const opts = { removeOnComplete: 10, removeOnFail: 100 };
if (measuring) {
  const facts = new Queue("facts", { connection });
  let all = true;   // the first sweep of a process goes back to the beginning: what was already sent counts once
  new Worker("facts", async () => { await measure.sweep(db, measuring, all ? 36_500 : 7); all = false; }, { connection, concurrency: 1 })
    .on("failed", (_, e) => console.error(`measure: ${e.message}`));
  await facts.upsertJobScheduler("sweep", { every: Number(env("MEASUREMENT_EVERY_MS", "900000")) }, { opts });
}

// Key moments for whoever runs the server, in their Telegram (team.ts). Off by default.
const telling = team.team(process.env, connection, measure.auth(process.env));
if (telling) {
  const moments = new Queue("team", { connection });
  new Worker("team", (job) => (job.name === "day" ? team.day(db, telling) : team.tell(db, telling)), { connection, concurrency: 1 })
    .on("failed", (_, e) => console.error(`team: ${e.message}`));
  await moments.upsertJobScheduler("tell", { every: Number(env("TEAM_EVERY_MS", "60000")) }, { name: "tell", opts });
  await moments.upsertJobScheduler("day", { pattern: "0 21 * * *", tz: telling.zone }, { name: "day", opts });
}

console.log(`worker: checking samples (model ${checker.FAKE_LABEL}${checker.enabled ? "" : ", disabled"})`);
