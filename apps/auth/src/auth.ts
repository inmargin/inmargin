// The identity provider: users, sessions, workspaces (better-auth organizations) and the OAuth 2.1 server that
// issues the JWT access tokens the API verifies against /api/auth/jwks.
import { oauthProvider } from "@better-auth/oauth-provider";
import { CLAIMS, SCOPES } from "@inmargin/contract";
import { betterAuth } from "better-auth";
import { APIError, createAuthMiddleware } from "better-auth/api";
import { jwt, organization } from "better-auth/plugins";
import { translator } from "@inmargin/i18n";
import { Pool } from "pg";
import { localeOf } from "./locale";
import { sendMail } from "./mail";

const env = (k: string, d?: string) => process.env[k] ?? d ?? (() => { throw new Error(`${k} is not set`); })();
export const AUTH_URL = env("AUTH_URL", "http://localhost:41710");
export const API_URL = env("API_URL", "http://localhost:41711");
/** The MCP server (apps/mcp), when there is one: a second resource, whose tokens the API also accepts. */
export const MCP_RESOURCE = process.env.MCP_URL ? `${process.env.MCP_URL}/mcp` : null;

// The issuer the OAuth metadata announces is https for any non-loopback host (even on a plain-http dev box), so the
// JWTs are signed with that same value; it is an identifier, never fetched.
export const ISSUER = (() => {
  const u = new URL(`${AUTH_URL}/api/auth`);
  if (!["localhost", "127.0.0.1", "[::1]"].includes(u.hostname)) u.protocol = "https:";
  return u.toString();
})();

export const pool = new Pool({ connectionString: env("AUTH_DATABASE_URL") });

const ALLOWLIST = (process.env.SIGNUP_ALLOWLIST ?? "").split(",").map((s) => s.trim().toLowerCase()).filter(Boolean);
const signupAllowed = (email: string) => {
  if (!ALLOWLIST.length) return true;
  const e = email.toLowerCase();
  return ALLOWLIST.some((a) => (a.startsWith("@") ? e.endsWith(a) : e === a));
};

/** The first workspace a user belongs to: the default when a session starts. */
async function firstWorkspace(userId: string): Promise<string | null> {
  const { rows } = await pool.query(`SELECT "organizationId" FROM member WHERE "userId" = $1 ORDER BY "createdAt" LIMIT 1`, [userId]);
  return rows[0]?.organizationId ?? null;
}

// Bound after `auth` exists: its hooks can't reference `auth` directly without making its type circular.
let createPersonalWorkspace: (userId: string) => Promise<string | null>;

export const auth = betterAuth({
  baseURL: AUTH_URL,
  secret: env("BETTER_AUTH_SECRET"),
  database: pool,
  emailAndPassword: {
    enabled: true,
    // "Forgot your password?": a link by email, good for an hour and once. Setting a new password signs out everywhere.
    sendResetPassword: async ({ user, url }, request) => {
      const { t } = translator(localeOf({ cookie: request?.headers.get("cookie"), accept: request?.headers.get("accept-language") }));
      await sendMail({ to: user.email, subject: t("mail_reset_subject"), paragraphs: [t("mail_reset_body"), url, t("mail_reset_ignore")] });
    },
    resetPasswordTokenExpiresIn: 3600,
    revokeSessionsOnPasswordReset: true,
    // Signed out everywhere means the apps too: their refresh tokens go (an access token they hold ends within the
    // hour), and so do the other reset links still in the inbox.
    onPasswordReset: async ({ user }) => {
      await pool.query(`DELETE FROM "oauthRefreshToken" WHERE "userId" = $1`, [user.id]);
      await pool.query(`DELETE FROM verification WHERE identifier LIKE 'reset-password:%' AND value = $1`, [user.id]);
    },
  },
  // The OAuth token endpoint replaces better-auth's own /token.
  disabledPaths: ["/token"],
  // The portal calls the token endpoint from its own origin.
  trustedOrigins: [AUTH_URL, ...(process.env.WEB_ORIGINS ?? "http://localhost:41712").split(",")],
  hooks: {
    // A client that registers without an application_type counts as "web", which may only return to https. MCP clients
    // on the person's computer return to http://127.0.0.1 and often don't say what they are: they are native apps.
    before: createAuthMiddleware(async (ctx) => {
      if (ctx.path !== "/oauth2/register" || ctx.body?.application_type) return;
      const uris: unknown = ctx.body?.redirect_uris;
      if (!Array.isArray(uris) || !uris.some((u) => /^http:/i.test(String(u)))) return;
      return { context: { body: { ...ctx.body, application_type: "native" } } };
    }),
  },
  databaseHooks: {
    user: {
      create: {
        // A public server limits who may sign up (SIGNUP_ALLOWLIST: emails and/or @domains); unset, anyone may.
        before: async (user) => {
          if (!signupAllowed(user.email)) throw new APIError("FORBIDDEN", { code: "SIGNUPS_CLOSED", message: "Sign-ups are closed on this server." });
          return { data: user };
        },
      },
    },
    session: {
      create: {
        // A session starts in the user's first workspace; everyone gets a personal one on their first session.
        before: async (session) => {
          let ws = await firstWorkspace(session.userId);
          ws ??= await createPersonalWorkspace(session.userId);
          return { data: { ...session, activeOrganizationId: ws } };
        },
      },
    },
  },
  plugins: [
    organization(),
    jwt({ jwt: { issuer: ISSUER } }),
    oauthProvider({
      loginPage: "/sign-in",
      consentPage: "/consent",
      scopes: ["openid", "profile", "email", "offline_access", ...Object.keys(SCOPES)],
      resources: [API_URL, ...(MCP_RESOURCE ? [MCP_RESOURCE] : [])],
      // The API is the one resource; scopes and the user's consent decide what a client gets, not a per-client link.
      enforcePerClientResources: false,
      // MCP clients and CLIs register themselves before anyone signs in.
      allowDynamicClientRegistration: true,
      allowUnauthenticatedClientRegistration: true,
      // A token acts in one workspace: the one active when the user authorized the client.
      postLogin: {
        page: "/select-workspace",
        shouldRedirect: ({ session }) => !session.activeOrganizationId,
        consentReferenceId: ({ session }) => {
          const ws = session.activeOrganizationId as string | undefined;
          if (!ws) throw new APIError("BAD_REQUEST", { error: "set_organization", error_description: "pick a workspace" });
          return ws;
        },
      },
      // A person's token: the workspace they authorized it in.
      customAccessTokenClaims: ({ referenceId }) => (referenceId ? { [CLAIMS.workspace]: referenceId } : {}),
    }),
  ],
});

createPersonalWorkspace = async (userId) => {
  const org = await auth.api.createOrganization({ body: { name: "Personal", slug: `personal-${userId.slice(0, 8).toLowerCase()}`, userId } });
  return org?.id ?? null;
};
