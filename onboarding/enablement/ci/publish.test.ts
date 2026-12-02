import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const publish = fileURLToPath(new URL("./publish.ts", import.meta.url));
const source = "a".repeat(40);
const archive = "apparent-onboarding-1.2.3.tgz";
const bytes = Buffer.from("synthetic package bytes");
const checksum = createHash("sha256").update(bytes).digest("hex");
const matchingRelease = {
  isDraft: false,
  assets: [{ name: archive, digest: `sha256:${checksum}` }],
};
const cases = [
  {
    name: "accepts identical published bytes",
    release: matchingRelease,
    status: 0,
    calls: ["view"],
  },
  {
    name: "rejects a collision",
    release: {
      ...matchingRelease,
      assets: [{ name: archive, digest: `sha256:${"f".repeat(64)}` }],
    },
    status: 1,
    calls: ["view"],
    diagnostic: /different package bytes/,
  },
  {
    name: "rejects a draft",
    release: { ...matchingRelease, isDraft: true },
    status: 1,
    calls: ["view"],
    diagnostic: /Could not verify the published/,
  },
  {
    name: "rejects missing release metadata",
    release: { isDraft: false, assets: [] },
    status: 1,
    calls: ["view"],
    diagnostic: /Could not verify the published/,
  },
  {
    name: "accepts an unused version",
    release: null,
    status: 0,
    calls: ["view", "ls-remote"],
  },
  {
    name: "rejects an unreleased tag",
    release: null,
    tag: true,
    status: 1,
    calls: ["view", "ls-remote"],
    diagnostic: /tag .* is unused/,
  },
  {
    name: "rejects unavailable release evidence",
    release: null,
    unavailable: true,
    status: 1,
    calls: ["view"],
    diagnostic: /temporary network failure/,
  },
  {
    name: "rejects a mismatched artifact source",
    release: matchingRelease,
    wrongSource: true,
    status: 1,
    calls: [],
    diagnostic: /identity does not match/,
  },
  {
    name: "publishes the canonical main candidate",
    release: null,
    main: true,
    status: 0,
    calls: ["view", "ls-remote", "create"],
  },
] as const;

const cli = `#!/usr/bin/env node
const fs = require("node:fs");
const path = require("node:path");
const input = JSON.parse(process.env.APPARENT_RELEASE_FIXTURE);
const tool = path.basename(process.argv[1]);
const action = tool === "gh" ? process.argv[3] : process.argv[2];
fs.appendFileSync(process.env.APPARENT_RELEASE_INVOCATIONS, action + "\\n");
if (action === "ls-remote") process.exit(input.tag ? 0 : 2);
if (action === "create") process.exit(0);
if (action !== "view") process.exit(99);
if (input.release) {
  console.log(JSON.stringify(input.release));
} else {
  console.error(input.unavailable ? "temporary network failure" : "release not found");
  process.exitCode = 1;
}
`;

for (const fixture of cases) {
  test(`Onboarding package gate ${fixture.name}`, () => {
    const root = mkdtempSync(
      join(tmpdir(), "apparent-dev-onboarding-release-"),
    );
    try {
      const log = join(root, "invocations");
      writeFileSync(log, "");
      for (const command of ["gh", "git"]) {
        writeFileSync(join(root, command), cli, { mode: 0o700 });
      }
      writeFileSync(join(root, archive), bytes);
      writeFileSync(
        join(root, `${archive}.sha256`),
        `${checksum}  ${archive}\n`,
      );
      writeFileSync(
        join(root, "package-receipt.json"),
        JSON.stringify({
          name: "@apparent/onboarding",
          version: "1.2.3",
          archive,
          sha256: checksum,
          source: "wrongSource" in fixture ? "b".repeat(40) : source,
        }),
      );
      const main = "main" in fixture;
      const result = spawnSync(
        process.execPath,
        [
          "--experimental-strip-types",
          publish,
          root,
          ...(main ? [] : ["--check"]),
        ],
        {
          encoding: "utf8",
          env: {
            PATH: [root, process.env.PATH ?? ""].join(delimiter),
            GITHUB_REPOSITORY: "tryapparent/apparent",
            GITHUB_SHA: source,
            GITHUB_REF: main ? "refs/heads/main" : "refs/pull/42/merge",
            GITHUB_EVENT_NAME: main ? "push" : "pull_request",
            APPARENT_RELEASE_FIXTURE: JSON.stringify(fixture),
            APPARENT_RELEASE_INVOCATIONS: log,
          },
        },
      );
      assert.equal(result.status, fixture.status, result.stderr);
      assert.deepEqual(
        readFileSync(log, "utf8").trim().split("\n").filter(Boolean),
        fixture.calls,
      );
      if ("diagnostic" in fixture)
        assert.match(result.stderr, fixture.diagnostic);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
}
