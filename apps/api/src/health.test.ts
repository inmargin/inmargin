import { afterEach, expect, test } from "bun:test";
import { Hono } from "hono";
import { healthz } from "./health";

const app = new Hono().get("/healthz", healthz);
const saved = process.env.BUILD_SHA;
afterEach(() => (saved === undefined ? delete process.env.BUILD_SHA : (process.env.BUILD_SHA = saved)));

test("says which build is running", async () => {
  process.env.BUILD_SHA = "abc12345";
  const res = await app.request("/healthz");
  expect(res.status).toBe(200);
  expect(await res.json()).toEqual({ status: "ok", version: "abc12345" });
});

test("a build without BUILD_SHA is dev", async () => {
  delete process.env.BUILD_SHA;
  expect(((await (await app.request("/healthz")).json()) as { version: string }).version).toBe("dev");
});
