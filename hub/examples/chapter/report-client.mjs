// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 Metalinxx Inc.
//
// A client's server reporting its own acts to a chapter hub (see CLIENTS.md, "Reporting what
// happened on your side"). Plain Node, nothing to install.
//
//   node report-client.mjs --keygen         print a new key pair
//   node report-client.mjs --check          sign a fixed example and compare it with the hub's own test
//   node report-client.mjs --demo           register, report, repeat, and be refused, on a throwaway hub
//       HUB_URL=http://127.0.0.1:18780  HUB_ADMIN_URL=http://127.0.0.1:18782
//
// `--demo` writes to the hub's permanent record. Run it only against a throwaway hub (demo-hub.sh).

import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, randomBytes, randomUUID, sign } from "node:crypto";
import { realpathSync } from "node:fs";
import { pathToFileURL } from "node:url";

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

/** The 64 hex digits the operator registers for this private key. */
export const publicKeyHex = (privateKey) =>
  Buffer.from(createPublicKey(privateKey).export({ format: "jwk" }).x, "base64url").toString("hex");

/**
 * The request for one report. Save `body` and `headers` before the first send, and send those same
 * bytes on every retry: nothing in them goes stale.
 *
 * `hubId` comes from your configuration. Don't read it from the hub on each send, or you will sign
 * for whichever hub answers.
 */
export function signedReport({ hubId, clientId, privateKey, report }) {
  const body = JSON.stringify(report);
  const toSign = `web4-hub client report v1\n${hubId}\n${clientId}\n${sha256(body)}\n`;
  return {
    body,
    headers: {
      "content-type": "application/json",
      "x-client-id": clientId,
      "x-client-signature": sign(null, Buffer.from(toSign), privateKey).toString("hex"),
    },
  };
}

/** A digest of content that stays with you. Keep the salt beside the content. */
export function saltedDigest(content, salt = randomBytes(16).toString("hex")) {
  return { salt, content_sha256: `sha256:${sha256(`${salt}\n${content}`)}` };
}

function keygen() {
  const { privateKey } = generateKeyPairSync("ed25519");
  return { privateKey, pem: privateKey.export({ type: "pkcs8", format: "pem" }), publicHex: publicKeyHex(privateKey) };
}

// The same key, ids and body as the hub's test `the_signed_bytes_match_the_example_client`.
const KNOWN = {
  publicHex: "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c",
  signature: "c9ee367034dc544d7a0c94987b68e2b0de36f3c32f1af8f537bf1c1122879e37f89dca6d5f69574f622883dab17e5749ecbf97d66c4a8bdc48fc2f38048d7e03",
};

function check() {
  // PKCS#8 wrapping of a raw 32-byte Ed25519 key. A test key: never use one like it.
  const der = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), Buffer.alloc(32, 7)]);
  const privateKey = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
  const { headers } = signedReport({
    hubId: "edf4d5ba-3cdd-4919-aaf7-bc2aa1d9d96f", clientId: "client-1", privateKey, report: { external_id: "log-41" },
  });
  const got = { publicHex: publicKeyHex(privateKey), signature: headers["x-client-signature"] };
  const ok = got.publicHex === KNOWN.publicHex && got.signature === KNOWN.signature;
  console.log(ok ? "ok: this signs exactly what the hub checks" : `MISMATCH ${JSON.stringify(got, null, 2)}`);
  return ok;
}

async function demo() {
  const hub = process.env.HUB_URL ?? "http://127.0.0.1:18780";
  const admin = process.env.HUB_ADMIN_URL ?? "http://127.0.0.1:18782";
  const post = async (url, body, headers = { "content-type": "application/json" }) => {
    const r = await fetch(url, { method: "POST", headers, body });
    return { status: r.status, body: await r.json() };
  };
  const expect = (what, got, status) => {
    console.log(`${got.status === status ? "ok  " : "FAIL"} ${what}: ${got.status} ${JSON.stringify(got.body)}`);
    if (got.status !== status) process.exitCode = 1;
    return got.body;
  };

  // The operator's part, once: register the site, and the public half of its key.
  const { privateKey, publicHex } = keygen();
  const { client_id: clientId } = expect("register the client", await post(`${admin}/admin/api/chapter/clients`,
    JSON.stringify({ name: "Example site", redirect_uris: ["https://site.example.org/auth/callback"] })), 200);
  expect("give it a key", await post(`${admin}/admin/api/chapter/clients/${clientId}/key`, JSON.stringify({ public_key: publicHex })), 200);
  const hubId = (await (await fetch(`${hub}/.well-known/web4-hub.json`)).json()).hub_lct_id; // a demo may; a site configures it

  // The site's part: one report per act.
  const { content_sha256 } = saltedDigest(JSON.stringify({ title: "Winter demo night", status: "published" }));
  // A random id, not the id of a row in the site's history: the record keeps it forever.
  const report = {
    external_id: randomUUID(), act: "event.publish", actor_kind: "person", actor: `r_${randomBytes(12).toString("hex")}`,
    occurred_at: new Date().toISOString(), ref: { type: "event", id: "e-9", url: "https://site.example.org/events/e-9" }, content_sha256,
  };
  const url = `${hub}/app/v1/reports`;
  const first = signedReport({ hubId, clientId, privateKey, report });
  expect("report it", await post(url, first.body, first.headers), 200);
  expect("send the same bytes again: repeat is true, nothing new is recorded", await post(url, first.body, first.headers), 200);
  const changed = signedReport({ hubId, clientId, privateKey, report: { ...report, act: "event.sign_off" } });
  expect("the same id with something changed is refused", await post(url, changed.body, changed.headers), 409);
  const elsewhere = signedReport({ hubId: "00000000-0000-4000-8000-000000000000", clientId, privateKey, report });
  expect("signed for another hub is refused", await post(url, elsewhere.body, elsewhere.headers), 401);
  const worker = signedReport({ hubId, clientId, privateKey, report: {
    external_id: randomUUID(), act: "message.send", actor_kind: "system", follows: report.external_id, occurred_at: new Date().toISOString(),
    ref: { type: "message", id: "m-3" }, content_sha256: saltedDigest("hello").content_sha256 } });
  expect("a worker's act names nobody and points at what led to it", await post(url, worker.body, worker.headers), 200);

  const seen = await (await fetch(`${admin}/admin/api/chapter/clients/${clientId}/reports`)).json();
  console.log(`\nWhat the operator sees:\n${JSON.stringify(seen, null, 2)}`);
}

// Run directly, not imported. The path is resolved and URL-encoded the way Node does it for
// `import.meta.url`; compared as typed, a space or a symlink in it would make every mode do nothing.
// A path that doesn't resolve (a server started as `node dist/server`, with no extension) isn't this file.
const runDirectly = () => {
  try {
    return import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href;
  } catch {
    return false;
  }
};
if (runDirectly()) {
  const mode = process.argv[2];
  if (mode === "--keygen") {
    const { pem, publicHex } = keygen();
    console.log(`Private key. Keep it in the site's secret store:\n${pem}\nPublic key, for the operator to register:\n${publicHex}`);
  } else if (mode === "--check") {
    process.exitCode = check() ? 0 : 1;
  } else if (mode === "--demo") {
    await demo();
  } else {
    console.error("usage: node report-client.mjs --keygen | --check | --demo");
    process.exitCode = 64;
  }
}
