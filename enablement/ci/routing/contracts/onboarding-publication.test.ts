import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { commands, selection } from "../../../local-tests/run.ts";
import { owners, routingProblems } from "../consumers.ts";

const selector = fileURLToPath(new URL("../../select.ts", import.meta.url));
const publisher = "onboarding/enablement/ci/publish.ts";
const fixture = "onboarding/enablement/ci/publish.test.ts";
const recipe = "onboarding/enablement/verification.json";
const packageLock = "onboarding/package-lock.json";
const compositionLock = "composition/onboarding/package-lock.json";
const unknown = "onboarding/enablement/ci/new-input.ts";
const broad = owners.filter((owner) => owner !== "engine-media");
const publisherCommand = { argv: ["node", "--test", fixture], cwd: "." };

test("Onboarding publication keeps its local fixture and preserves mixed and unknown consumers", () => {
  const cwd = mkdtempSync(join(tmpdir(), "apparent-dev-onboarding-routing-"));
  const env = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")),
  );
  const git = (...args: string[]) =>
    execFileSync(
      "git",
      ["-c", "core.hooksPath=/dev/null", "-c", "commit.gpgsign=false", ...args],
      { cwd, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
    ).trim();
  const cases = [
    { paths: [publisher], selected: ["onboarding"] },
    { paths: [fixture], selected: ["onboarding"] },
    { paths: [recipe], selected: ["onboarding"] },
    {
      paths: [publisher, packageLock],
      selected: ["capture", "desktop", "onboarding"],
    },
    {
      paths: [publisher, compositionLock],
      selected: ["desktop", "onboarding"],
    },
    { paths: [publisher, unknown], selected: broad },
  ];
  try {
    git("init", "-qb", "main");
    git("config", "user.name", "CI fixture");
    git("config", "user.email", "ci@example.invalid");
    for (const path of [
      publisher,
      fixture,
      recipe,
      packageLock,
      compositionLock,
    ]) {
      mkdirSync(dirname(join(cwd, path)), { recursive: true });
      writeFileSync(join(cwd, path), "before");
    }
    git("add", ".");
    git("commit", "-qm", "baseline");
    const base = git("rev-parse", "HEAD");
    for (const { paths, selected } of cases) {
      git("checkout", "--detach", base);
      for (const path of paths) writeFileSync(join(cwd, path), "after");
      git("add", ".");
      git("commit", "-qm", paths.join(" "));
      const head = git("rev-parse", "HEAD");
      const hosted = JSON.parse(
        execFileSync(process.execPath, [selector, "--admit"], {
          cwd,
          encoding: "utf8",
          env: {
            ...env,
            BASE_SHA: base,
            GITHUB_SHA: head,
            GITHUB_EVENT_NAME: "pull_request",
            GITHUB_OUTPUT: join(cwd, ".git/selection"),
          },
        }),
      ) as ReturnType<typeof selection>;
      const local = selection(base, head, cwd);
      assert.deepEqual(hosted.selected, selected, paths.join(" "));
      assert.deepEqual(local.selected, hosted.selected);
      assert.deepEqual(local.plan, hosted.plan);
      assert.equal(hosted.macos, paths.length > 1);
      assert.equal(hosted.installer, paths.length > 1);
      assert.deepEqual(routingProblems(hosted), []);
      const planned = commands(
        local.selected,
        base,
        head,
        "linux",
        local.rustChanged,
        { paths: local.paths, local: true },
      );
      assert.deepEqual(
        planned.filter((command) => command.argv.includes(fixture)),
        paths.includes(recipe) ? [] : [publisherCommand],
      );
    }
    const missing = selection("0".repeat(40), base, cwd);
    assert.deepEqual(missing.selected, broad);
    assert.equal(missing.inputProofKnown, false);
  } finally {
    rmSync(cwd, { force: true, recursive: true });
  }
});
