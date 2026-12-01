const { test } = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");
const fs = require("node:fs/promises");
const os = require("node:os");
const frontend = path.resolve(
  __dirname,
  "../../../capture/desktop/ui/frontend",
);
const requireFrontend = require("node:module").createRequire(
  path.join(frontend, "package.json"),
);
const { _electron: electron, expect } = requireFrontend("@playwright/test");
test("first recording draws an independent reminder beside stable controls", async (t) => {
  const home = await fs.mkdtemp(path.join(os.tmpdir(), "pill-notes-"));
  const app = await electron.launch({
    args: [path.join(frontend, "tests/pill/host.cjs"), "--no-sandbox"],
    env: {
      ...process.env,
      HOME: home,
      XDG_CONFIG_HOME: path.join(home, "config"),
    },
  });
  t.after(async () => {
    await app.close().catch(() => {});
    await fs.rm(home, { recursive: true, force: true });
  });
  const page = await app.firstWindow();
  let revision = 0;
  const publish = async (count, noteTip = null, drawTipMs = null) => {
    const state = {
      revision: ++revision,
      phase: "recording",
      clock: "00:12",
      label: "Recording",
      warning: null,
      notice: null,
      reducedMotion: false,
      draggable: true,
      inputWaveform: Array(24).fill(0.2),
      noteCount: count,
      noteTip,
      drawTipMs,
      actions: [
        "cancel",
        "whiteboard",
        "finish",
        ...(count ? ["notes"] : []),
      ].map((id) => ({
        id,
        label: {
          whiteboard: "Whiteboard",
          finish: "Finish",
          cancel: "Cancel",
          notes: "Open notes",
        }[id],
        enabled: true,
        selected: false,
        primary: id === "finish",
      })),
    };
    await app.evaluate(
      (_e, state) =>
        process.stdin.emit(
          "data",
          JSON.stringify({ type: "state", view: state }) + "\n",
        ),
      state,
    );
    await expect(page.locator("main")).toHaveAttribute(
      "data-revision",
      String(revision),
    );
    await expect(page.locator(".input-bloom__ring")).toBeVisible();
    await page.evaluate(() => document.fonts.ready);
    await page.evaluate(
      (revision) => window.apparentPill.layout(revision),
      revision,
    );
  };
  await publish(0);
  const visible = await app.evaluate(({ BrowserWindow }) => {
    const pill = BrowserWindow.getAllWindows()[0];
    const windowId = Number(pill.getMediaSourceId().split(":")[1]);
    process.stdin.emit(
      "data",
      JSON.stringify({ type: "activate", windowId }) + "\n",
    );
    return pill.isVisible();
  });
  assert.equal(visible, true, "the parent activates the ready notes window");
  const draw = page.getByRole("region", { name: "Draw on your screen" });
  const dismissDraw = page.getByRole("button", {
    name: "Dismiss drawing reminder",
  });
  const row = page.locator(".pill-row");
  for (const theme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme: theme, reducedMotion: "reduce" });
    for (const width of [920, 320]) {
      await publish(0);
      const previous = await page
        .getByRole("button", { name: "Finish" })
        .evaluate((element) => [
          window.screenX + element.getBoundingClientRect().left,
          window.screenY + element.getBoundingClientRect().top,
        ]);
      await page
        .locator("main")
        .evaluate(
          (main, width) => main.style.setProperty("--pill-limit", width + "px"),
          width,
        );
      await publish(0, null, 12000);
      await expect(
        draw.getByText("Hold Shift and move your pointer."),
      ).toBeVisible();
      await expect(draw.locator("kbd")).toHaveAttribute("data-pressed", "true");
      const [pillBounds, drawBounds] = await Promise.all([
        row.boundingBox(),
        draw.boundingBox(),
      ]);
      assert.ok(
        drawBounds.width <= width &&
          drawBounds.y - pillBounds.y - pillBounds.height === 8,
      );
      assert.ok(
        Math.abs(
          drawBounds.x +
            drawBounds.width / 2 -
            pillBounds.x -
            pillBounds.width / 2,
        ) <= 1,
      );
      const current = await page
        .getByRole("button", { name: "Finish" })
        .evaluate((element) => [
          window.screenX + element.getBoundingClientRect().left,
          window.screenY + element.getBoundingClientRect().top,
        ]);
      assert.deepEqual(current, previous);
      if (process.env.APPARENT_LIVE_PROOF) {
        const file = `draw-tip-${theme}-${width}.png`;
        await page.locator("main").screenshot({
          path: path.join(process.env.APPARENT_LIVE_PROOF, file),
        });
      }
      await dismissDraw.focus();
      await expect(dismissDraw).toHaveCSS("outline-style", "solid");
      await page.keyboard.press("Escape");
      await expect(draw).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Finish" })).toBeFocused();
      await publish(0, null, 12000);
      await expect(draw).toHaveCount(0);
      await publish(0);
    }
    await page
      .locator("main")
      .evaluate((main) => main.style.removeProperty("--pill-limit"));
  }
  await publish(0, null, 12000);
  await dismissDraw.click();
  await expect(draw).toHaveCount(0);
  await publish(0);
  await app.evaluate(({ BrowserWindow, screen }) => {
    const pill = BrowserWindow.getAllWindows()[0];
    const bounds = pill.getBounds();
    const { y, height } = screen.getDisplayMatching(bounds).workArea;
    pill.setPosition(bounds.x, y + height - bounds.height);
  });
  const previousTop = await row.evaluate(
    (element) => window.screenY + element.getBoundingClientRect().top,
  );
  await publish(0, null, 12000);
  const [pillBounds, drawBounds] = await Promise.all([
    row.boundingBox(),
    draw.boundingBox(),
  ]);
  assert.equal(pillBounds.y - drawBounds.y - drawBounds.height, 8);
  assert.equal(
    await row.evaluate(
      (element) => window.screenY + element.getBoundingClientRect().top,
    ),
    previousTop,
  );
  await publish(0);
  await page.clock.install();
  await publish(0, null, 12000);
  await dismissDraw.focus();
  await page.clock.runFor(13000);
  await expect(draw).toBeVisible();
  await page.getByRole("button", { name: "Finish" }).hover();
  await page.getByRole("button", { name: "Finish" }).focus();
  await page.clock.runFor(13000);
  await expect(draw).toHaveCount(0);
  await publish(0);
});
