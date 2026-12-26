// Asks npm for the permission to publish that `npm publish` would ask for, and
// throws it away: it says whether npm trusts this workflow, and publishes nothing.
// `npm publish` hides the reason of a refusal, and its `--dry-run` passes without
// any permission, so neither can stand in for this.
//
// It only works inside GitHub Actions, in a job with `id-token: write` of the
// workflow file that the package names as its trusted publisher.
import { readFileSync } from "node:fs";

const registry = process.env.NPM_REGISTRY ?? "https://registry.npmjs.org";
const { name } = JSON.parse(readFileSync(new URL("../npm/package.json", import.meta.url)));

function fail(message) {
  console.error(`::error::${message}`);
  process.exit(1);
}

// The answers can hold a credential: only the status and npm's own message are ever printed.
async function ask(what, url, options) {
  try {
    const response = await fetch(url, { ...options, signal: AbortSignal.timeout(20_000) });
    const body = await response.json().catch(() => ({}));
    return { ok: response.ok, status: response.status, body };
  } catch (error) {
    return fail(`${what} did not answer: ${error.message}`);
  }
}

const { ACTIONS_ID_TOKEN_REQUEST_URL: idUrl, ACTIONS_ID_TOKEN_REQUEST_TOKEN: idToken } = process.env;
if (!idUrl || !idToken) fail("GitHub gave this job no identity: it needs `permissions: id-token: write`.");

const url = new URL(idUrl);
url.searchParams.set("audience", `npm:${new URL(registry).hostname}`);
const identity = await ask("GitHub", url, { headers: { Authorization: `Bearer ${idToken}` } });
if (!identity.ok || !identity.body.value) fail(`GitHub refused the identity of this job (HTTP ${identity.status}).`);

const answer = await ask("npm", new URL(`/-/npm/v1/oidc/token/exchange/package/${encodeURIComponent(name)}`, registry), {
  method: "POST",
  headers: { Authorization: `Bearer ${identity.body.value}` },
});
if (answer.status >= 500 || answer.status === 429) fail(`npm could not answer now (HTTP ${answer.status}): run this again later.`);
if (!answer.ok || !answer.body.token) {
  fail(
    `npm does not trust this workflow to publish ${name} (HTTP ${answer.status}: ${answer.body.message ?? "no message"}). ` +
      `On npmjs.com, the Trusted Publisher of ${name} must name the repository ${process.env.GITHUB_REPOSITORY}, ` +
      "the workflow file release.yml and no environment.",
  );
}
console.log(`npm trusts this workflow for ${name}. Nothing was published.`);
