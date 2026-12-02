// Background work, off the request path. A sample sent without issues (the writer sent it before a check came back,
// or a client that doesn't check) is checked here, and its issues join the memory.
import * as checker from "@inmargin/checker";
import { connect } from "@inmargin/db";
import { Worker } from "bullmq";
import IORedis from "ioredis";
import { checkSample, type Job } from "./check";

const env = (k: string, d?: string) => process.env[k] ?? d ?? (() => { throw new Error(`${k} is not set`); })();
const db = connect(env("DATABASE_URL"));
const connection = new IORedis(env("REDIS_URL", "redis://localhost:41721"), { maxRetriesPerRequest: null });
const NATIVE = process.env.DEFAULT_NATIVE_LANGUAGE;

new Worker<Job>("samples", (job) => checkSample(db, job.data, checker.check, NATIVE), { connection, concurrency: 4 });

console.log(`worker: checking samples (model ${checker.FAKE_LABEL}${checker.enabled ? "" : ", disabled"})`);
