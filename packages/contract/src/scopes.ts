// OAuth scopes the API understands. The identity provider advertises them; the API checks them per route.
export const SCOPES = {
  check: "Send text to be checked or rewritten (it is not stored)",
  "memory:read": "Read your writing memory: samples, issues and patterns",
  "memory:write": "Add to your writing memory",
} as const;
export type Scope = keyof typeof SCOPES;

/** Claim names inmargin adds to access tokens. */
export const CLAIMS = { workspace: "workspace" } as const;
