import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import {
  expect,
  launchRecording,
  settingsFixture,
} from "./recording-settings-harness.ts";

test("Recording startup failures report the missing Electron module", {
  timeout: 30_000,
}, async () => {
  const app = await mkdtemp(join(tmpdir(), "recording-startup-"));
  try {
    await writeFile(join(app, "package.json"), '{"main":"main.cjs"}');
    await writeFile(join(app, "main.cjs"), `
      const { app } = require("electron");
      app.whenReady().then(() => {
        try {
          require("./missing-recording-startup.cjs");
        } catch (error) {
          console.error(error.message);
          app.exit(1);
        }
      });
    `);
    const { open, close } = await launchRecording(app);
    try {
      await assert.rejects(
        open(),
        /Electron stderr:[\s\S]*Cannot find module '\.\/missing-recording-startup\.cjs'/,
      );
    } finally {
      await close();
    }
  } finally {
    await rm(app, { recursive: true, force: true });
  }
});

test("staged Recording opens directly, receives native facts and saves only on its active route", {
  timeout: 60_000,
}, async () => {
  const { child, send, open, close } = await launchRecording();
  const fixture = settingsFixture(send);
  const { recording } = fixture;
  const actions: Record<string, unknown>[] = [];
  let heldT3: unknown;
  const disconnected = { t3Saved: false, t3Configured: false };
  let t3Facts: typeof disconnected & {
    t3Connections?: { origin: string; expiresAt: number }[];
  } = disconnected;
  createInterface({ input: child.stdout }).on("line", (line) => {
    const action = JSON.parse(line);
    actions.push(action);
    if (action.action === "agents-preference") {
      if (action.setting === "t3" && typeof action.enabled === "boolean") {
        heldT3 = action.request;
      } else {
        send({
          type: "agents-result",
          request: action.request,
          facts: t3Facts,
        });
      }
    }
    fixture.receive(action);
  });
  try {
    const { page, setVariant } = await open();
    const proof = process.env.APPARENT_RECORDING_PROOF;
    if (proof) await mkdir(proof, { recursive: true });
    async function screenshot(name: string) {
      if (proof)
        await page.screenshot({
          path: join(proof, `${name}.png`),
          animations: "disabled",
        });
    }
    await expect(page).toHaveTitle("Apparent Settings — Recording");
    await expect(page.getByRole("status")).toHaveText(
      "Loading recording settings…",
    );
    recording.show();
    const input = page.getByRole("combobox", { name: "Input", exact: true });
    await expect(input).toBeVisible();
    await expect(page.getByRole("meter")).toHaveAttribute(
      "aria-valuenow",
      "45",
    );
    const context = page.getByRole("switch", { name: "Recording context for agents" });
    const access = page.getByRole("button", { name: "Enable desktop accessibility" });
    await expect(context).toBeChecked();
    await expect(access).toBeVisible();
    assert.equal(actions.some((action) => action.key === "contextAccessibility"), false);
    await context.press("Space");
    await expect(context).not.toBeChecked();
    await expect(access).toHaveCount(0);
    await expect(context).toBeEnabled();
    await context.press("Space");
    await expect(context).toBeChecked();
    await expect(context).toBeFocused();
    assert.equal(actions.some((action) => action.key === "contextAccessibility"), false);
    const contextSection = page.getByRole("region", { name: "Agent handoff" });
    const volumeSection = page.getByText("Other-app volume", { exact: true });
    const volumeSwitch = page.getByRole("switch", {
      name: "Lower volume while recording",
    });
    const volumeSlider = page.getByRole("slider", { name: "Lower to" });
    await expect(volumeSection).toHaveCount(0);
    await expect(volumeSwitch).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Lower to" })).toHaveCount(0);
    await expect(
      page.getByRole("button", { name: "Set up and test volume lowering" }),
    ).toHaveCount(0);
    for (const change of [
      { key: "lowerPlayback", value: true },
      { key: "playbackLevel", value: 35 },
      { key: "videoExport", value: false },
    ]) {
      await assert.rejects(
        page.evaluate(
          (change) => Reflect.get(window, "apparentRecording").save(change),
          change,
        ),
        /Recording preference unavailable/,
      );
      assert.equal(actions.some((action) => action.key === change.key), false);
    }
    const exportSection = page.getByRole("region", { name: "Export", exact: true });
    const exportGuide = exportSection.getByText(
      "To save your latest capture as an MP4, choose Export Latest Video… from the Apparent menu.",
      { exact: true },
    );
    const wordmark = page.getByRole("img", { name: "Apparent", exact: true });
    for (const width of [720, 640]) {
      for (const colorScheme of ["light", "dark"] as const) {
        await setVariant(width, colorScheme);
        const expectedLeft =
          width === 720 ? 24 : process.platform === "darwin" ? 88 : 16;
        assert.equal((await wordmark.boundingBox())?.x, expectedLeft);
        await input.focus();
        await expect(input).toBeFocused();
        assert.equal(
          await page.evaluate(
            () => document.documentElement.scrollWidth <= innerWidth,
          ),
          true,
        );
        await screenshot(`recording-${width}-${colorScheme}`);
        await contextSection.scrollIntoViewIfNeeded();
        await expect(access).toBeInViewport({ ratio: 1 });
        await screenshot(`agent-context-${width}-${colorScheme}`);
        await exportGuide.scrollIntoViewIfNeeded();
        await expect(exportGuide).toBeInViewport({ ratio: 1 });
        await expect(exportSection.getByRole("switch")).toHaveCount(0);
        await screenshot(`video-export-${width}-${colorScheme}`);
      }
    }
    await access.press("Enter");
    await expect(page.getByText("Desktop accessibility is on.")).toBeVisible();
    await expect(context).toBeFocused();
    assert.equal(actions.filter((action) => action.key === "contextAccessibility").length, 1);
    recording.mac();
    await expect(page.getByText(/Allow Apparent in System Settings/)).toBeVisible();
    await expect(
      page.getByRole("combobox", { name: "Language" }),
    ).toBeVisible();
    await expect(
      page.getByText("Downloading the speech model… 40%"),
    ).toBeVisible();
    await expect(volumeSection).toBeVisible();
    await expect(volumeSwitch).toBeChecked();
    await expect(volumeSlider).toBeEnabled();
    recording.refuse = true;
    await volumeSwitch.press("Space");
    const error = page.getByRole("alertdialog", {
      name: "Couldn’t confirm the recording preference",
    });
    await expect(error).toBeVisible();
    await expect(volumeSwitch).toBeChecked();
    recording.refuse = false;
    await error.getByRole("button", { name: "Try again" }).press("Enter");
    await expect(error).not.toBeVisible();
    await expect(volumeSwitch).not.toBeChecked();
    await expect(volumeSwitch).toBeFocused();

    recording.hex();
    const language = page.getByRole("textbox", { name: "Hex language" });
    const apply = page.getByRole("button", { name: "Apply", exact: true });
    await expect(language).toBeVisible();
    await expect(
      page.getByRole("combobox", { name: "Hex model" }),
    ).toBeVisible();
    for (const width of [720, 640]) {
      for (const theme of ["light", "dark"] as const) {
        await setVariant(width, theme);
        await language.focus();
        await expect(apply).toBeDisabled();
        await expect(apply).toBeInViewport({ ratio: 1 });
        await expect(apply).toHaveCSS("background-color", "rgb(245, 240, 232)");
        assert.notEqual(
          await apply.evaluate((el) => getComputedStyle(el).color),
          await apply.evaluate((el) => getComputedStyle(el).backgroundColor),
        );
        await screenshot(`hex-disabled-${width}-${theme}`);
        await language.fill("9");
        await expect(language).toHaveAttribute("aria-invalid", "true");
        await expect(page.getByText(/^Invalid code\./)).toBeInViewport();
        await expect(apply).toBeDisabled();
        await screenshot(`hex-invalid-${width}-${theme}`);
        await language.fill("nl");
        await page.keyboard.press("Tab");
        await expect(apply).toBeEnabled();
        await expect(apply).toHaveCSS("background-color", "rgb(183, 165, 216)");
        await expect(apply).toBeFocused();
        await expect(apply).toHaveCSS("outline-style", "solid");
        await screenshot(`hex-apply-focus-${width}-${theme}`);
        await language.fill("en");
      }
    }
    await expect(page.getByRole("meter")).toHaveCount(0);
    await expect
      .poll(() =>
        actions.some(
          (action) =>
            action.action === "recording-meter" && action.visible === false,
        ),
      )
      .toBe(true);
    recording.linux();
    await expect(volumeSection).toHaveCount(0);

    const startUrl = page.url();
    const navigate = async (pane: string) => {
      if (await page.locator(".settings-navigation-compact").isVisible()) {
        await page
          .getByRole("button", { name: /^Settings pages,/ })
          .press("Enter");
      }
      await page
        .getByRole("button", { name: pane, exact: true })
        .press("Enter");
      await expect(page).toHaveTitle(`Apparent Settings — ${pane}`);
    };
    await navigate("General");
    assert.equal(
      await page.evaluate(async () => {
        try {
          await Reflect.get(window, "apparentRecording").save({
            key: "transcriber",
            value: "hex",
          });
          return false;
        } catch {
          return true;
        }
      }),
      true,
    );
    await navigate("Recording");
    assert.equal(page.url(), startUrl);
    await expect(exportGuide).toBeVisible();

    for (const width of [740, 640])
      for (const theme of ["light", "dark"] as const) {
        const variant = `${width}-${theme}`;
        await setVariant(width, theme);
        assert.equal(
          await page
            .locator(".settings-content")
            .evaluate((el) => el.scrollWidth <= el.clientWidth),
          true,
        );
        await expect(page.getByRole("navigation", { name: "Jump to" })).toHaveCount(0);
        await expect(input).toBeInViewport({ ratio: 1 });
        await screenshot(`opening-${variant}`);

        fixture.pickerSupported = theme === "light";
        await navigate("Permissions");
        const picker = page.getByRole("switch", {
          name: "Skip screen selection",
        });
        if (fixture.pickerSupported) await expect(picker).toBeEnabled();
        else await expect(picker).toBeDisabled();
        await screenshot(`screen-selection-${variant}`);
        await navigate("Recording");

        await navigate("Agents");
        const t3 = page.getByRole("switch", { name: "Send recordings to T3 Code" });
        await expect(t3).toBeEnabled();
        await expect(t3).toHaveAccessibleDescription(/Choose a T3 Code thread/);
        await expect(t3).not.toBeChecked();
        await expect(page.getByRole("heading", { name: "Computers" })).toHaveCount(0);
        await screenshot(`send-${variant}`);
        await navigate("Recording");

        t3Facts = {
          ...disconnected,
          t3Configured: true,
          t3Connections: [
            { origin: "https://studio.example", expiresAt: 4_000_000_000_000 },
            { origin: "https://expired.example", expiresAt: 0 },
          ],
        };
        await navigate("Agents");
        await expect(t3).not.toBeChecked();
        await expect(page.getByRole("button", { name: "Pair with a link" })).toHaveCount(0);
        heldT3 = undefined;
        await t3.press("Space");
        await expect.poll(() => heldT3).toBeDefined();
        await expect(t3).toHaveAttribute("aria-busy", "true");
        await expect(t3).toHaveCSS("cursor", "wait");
        await expect(t3).not.toBeChecked();
        t3Facts = { ...t3Facts, t3Saved: true };
        send({ type: "agents-result", request: heldT3, facts: t3Facts });
        await expect(t3).toBeChecked();
        await expect(page.getByText("Pairing expired", { exact: true })).toBeVisible();
        const manual = page.getByRole("button", { name: "Pair with a link" });
        await manual.press("Enter");
        await expect(page.getByRole("dialog", { name: "Pair with a link" })).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(manual).toBeFocused();
        await screenshot(`send-connected-on-${variant}`);
        heldT3 = undefined;
        await t3.press("Space");
        await expect.poll(() => heldT3).toBeDefined();
        send({ type: "agents-result", request: heldT3, facts: { error: "config_write_failed" } });
        const failure = page.getByRole("alertdialog", { name: "Unable to save T3 sending preference" });
        await expect(failure.getByRole("button", { name: "Refresh T3 sending" })).toBeFocused();
        await page.keyboard.press("Escape");
        const refresh = page.getByRole("button", { name: "Refresh T3 sending" });
        await expect(refresh).toBeFocused();
        heldT3 = undefined;
        await refresh.press("Enter");
        await expect(t3).toBeChecked();
        await expect(t3).toBeFocused();
        assert.equal(heldT3, undefined);
        t3Facts = disconnected;
        await navigate("Recording");

        await navigate("Permissions");
        await expect(
          page.getByRole("heading", {
            name: fixture.pickerSupported ? "Input devices" : "Microphone",
            exact: true,
          }),
        ).toBeVisible();
        await screenshot(`permissions-${variant}`);
        await navigate("Recording");

        for (const [pane, heading, name] of [
          ["Recording", "Transcription after recording", "transcription"],
          ["Labs", "Live local transcription", "transcription-live"],
          ["Recording", "Notes", "notes"],
          ["Labs", "Public sharing links", "public-links"],
        ]) {
          if (pane !== "Recording") await navigate(pane);
          const target = page
            .getByText(heading, { exact: true })
            .and(page.locator("h1, h2, legend"));
          await target.scrollIntoViewIfNeeded();
          if (name === "notes") {
            await expect(
              page.getByText(/tap Shift twice quickly.*open the note editor/),
            ).toBeInViewport();
            await expect(
              page.getByRole("switch", { name: /notes/i }),
            ).toHaveCount(0);
          }
          if (name === "transcription-live") {
            await expect(
              page.getByText(/live preview of your English speech/),
            ).toBeInViewport();
          }
          await screenshot(`${name}-${variant}`);
          if (pane !== "Recording") await navigate("Recording");
        }
        await navigate("Handoff");
        const autoPaste = page.getByRole("switch", { name: "Auto paste" });
        await expect(autoPaste).toBeChecked();
        await expect(autoPaste).toBeEnabled();
        await expect(autoPaste).toHaveAccessibleDescription(/You decide when to send/);
        await screenshot(`handoff-${variant}`);
        await autoPaste.press("Space");
        await expect(autoPaste).not.toBeChecked();
        await expect(autoPaste).toBeFocused();
        await navigate("Recording");
        await navigate("Handoff");
        await expect(autoPaste).not.toBeChecked();
        fixture.refuseAutoPaste = true;
        await autoPaste.press("Space");
        const retry = page.getByRole("button", { name: "Refresh preference" });
        await expect(page.getByRole("alert")).toContainText("Couldn’t confirm");
        await expect(retry).toBeFocused();
        await screenshot(`handoff-refused-${variant}`);
        fixture.refuseAutoPaste = false;
        await retry.press("Enter");
        await expect(autoPaste).toBeEnabled();
        await expect(autoPaste).toBeFocused();
        await autoPaste.press("Space");
        await expect(autoPaste).toBeChecked();
        await navigate("Recording");
      }
    await navigate("Agents");
    await expect(page.getByRole("heading", { name: "Send recordings to T3 Code" })).toBeVisible();
    assert.equal(page.url(), startUrl);
    await navigate("Recording");
    assert.equal(
      await page.evaluate(async () => {
        try {
          await Reflect.get(window, "apparentRecording").save({
            key: "doubleShiftNotes",
            value: false,
          });
          return false;
        } catch {
          return true;
        }
      }),
      true,
    );
  } finally {
    await close();
  }
});
