// Run from project root after cargo build --example canvas_test.
// Opens an ephemeral LAN host. Run only on a trusted network.
// npm install --prefix /tmp/canvas-pw playwright
// /tmp/canvas-pw/node_modules/.bin/playwright install chromium
// NODE_PATH=/tmp/canvas-pw/node_modules node scripts/test-canvas.cjs
const { chromium } = require("playwright");
const { spawn } = require("node:child_process");
const { createInterface } = require("node:readline");
const assert = require("node:assert/strict");

async function test() {
  const browser = await chromium.launch({ channel: "chromium" });
  const proc = spawn("target/debug/examples/canvas_test", [], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  const lines = createInterface({ input: proc.stdout })[Symbol.asyncIterator]();
  async function command(cmd) {
    if (cmd) proc.stdin.write(cmd + "\n");
    const { value } = await lines.next();
    assert.ok(value, "fixture exited");
    return value;
  }
  const errors = [];
  async function open(url, width) {
    const page = await browser.newPage({
      viewport: { width, height: 780 },
      userAgent:
        width === 820
          ? "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15) Safari/605.1.15"
          : width === 390
            ? "Mozilla/5.0 (Linux; Android 10; K) Chrome/120 Mobile"
            : undefined,
      hasTouch: width < 1000,
      isMobile: width < 1000,
    });
    page.on("pageerror", (e) => errors.push(e.message));
    page.on("request", (r) => {
      if (new URL(r.url()).origin !== new URL(url).origin)
        errors.push("external resource");
    });
    if (width === 820)
      await page.addInitScript(() => {
        Object.defineProperty(navigator, "maxTouchPoints", { value: 5 });
      });
    await page.goto(url);
    return page;
  }
  async function stroke(page, y) {
    if (page.viewportSize().width < 1000) {
      const session = await page.context().newCDPSession(page);
      for (let i = 0; i <= 12; i++)
        await session.send("Input.dispatchTouchEvent", {
          type: i ? "touchMove" : "touchStart",
          touchPoints: [{ x: 135 + i * 12, y: y + i * 4 }],
        });
      await session.send("Input.dispatchTouchEvent", {
        type: "touchEnd",
        touchPoints: [],
      });
      return session.detach();
    }
    await page.mouse.move(135, y);
    await page.mouse.down();
    await page.mouse.move(285, y + 50, { steps: 12 });
    await page.mouse.up();
  }
  try {
    const local = await command();
    const host = await open(local, 1200);
    const url = await command("share");
    assert.notEqual(new URL(url).hostname, "127.0.0.1");
    const tablet = await open(url, 820),
      phone = await open(url, 390);
    const pages = [host, tablet, phone];
    const converge = async (n) => {
      await Promise.all(
        pages.map((p) =>
          p.waitForFunction((n) => list().length === n && !ops.length, n, {
            timeout: 15000,
          }),
        ),
      );
      const snapshots = await Promise.all(
        pages.map((p) => p.evaluate(() => objects)),
      );
      assert.deepEqual(snapshots[0], snapshots[1]);
      assert.deepEqual(snapshots[0], snapshots[2]);
      assert.deepEqual(JSON.parse(await command("read")).objects, snapshots[0]);
    };
    await Promise.all(pages.map((p) => p.waitForFunction(() => rev >= 0)));
    const machine = require("node:os").hostname().replace(/\.local$/, "").slice(0, 36);
    await phone.waitForFunction(
      (machine) => Object.values(peers).some((p) => p.host && p.name === machine),
      machine,
    );
    assert.equal(await tablet.evaluate(() => deviceName), "iPad");
    assert.equal(await phone.evaluate(() => deviceName), "Teléfono Android");
    assert.equal(
      await phone.evaluate(() =>
        browserDevice({ userAgent: "Mozilla/5.0 (Linux; Android 13; Pixel 7 Build/TQ1A) Mobile" }),
      ),
      "Pixel 7",
    );
    for (const value of ["Mesa de diseño", ""]) {
      phone.once("dialog", (dialog) => dialog.accept(value));
      await phone.locator("#options").click();
      await phone.getByRole("button", { name: "Mi nombre", exact: true }).click();
      await host.waitForFunction(
        (expected) => Object.values(peers).some((p) => p.name === expected),
        value || "Teléfono Android",
      );
    }
    console.log("Host name, browser device labels and alias reset OK");
    await host.mouse.move(400, 310);
    await host.mouse.down();
    if (process.env.CANVAS_LATENCY) {
      // Measure delivery to the remote editor. OS composition and display
      // latency are outside this browser test.
      const times = [];
      for (let i = 1; i <= 20; i++) {
        const start = performance.now();
        await host.mouse.move(400 + i * 8, 310 + i);
        const x = await host.evaluate(() => pointer.x);
        await phone.waitForFunction(
          (x) => Object.values(peers).some((p) => p.host && p.pointer?.x === x),
          x,
          { timeout: 3000 },
        );
        times.push(Math.round(performance.now() - start));
        await host.waitForTimeout((i * 29) % 100);
      }
      times.sort((a, b) => a - b);
      console.log("Remote pointer median (ms)", (times[9] + times[10]) / 2);
    }
    await host.mouse.move(480, 340, { steps: 5 });
    await phone.waitForFunction(() =>
      Object.values(peers).some(
        (p) =>
          p.host &&
          p.pointer &&
          p.color &&
          p.name &&
          p.draft?.points.length > 1,
      ),
    );
    const joining = await open(url, 640);
    await joining.waitForFunction(
      () =>
        rev >= 0 &&
        Object.values(peers).some((p) => p.draft?.points.length > 1),
    );
    await host.mouse.up();
    await joining.waitForFunction(
      () => list().length === 1 && Object.values(peers).every((p) => !p.draft),
    );
    await joining.close();
    await converge(1);
    await host.locator("#undo").click();
    await converge(0);
    console.log(
      "Provisional stroke, named cursor and join during live edit OK",
    );
    await Promise.all(pages.map((p, i) => stroke(p, 175 + i * 100)));
    await converge(3);
    if (process.env.CANVAS_SCREENSHOTS) {
      for (const [i, p] of pages.entries())
        await p.screenshot({
          path: require("node:path").join(
            process.env.CANVAS_SCREENSHOTS,
            ["desktop", "tablet", "mobile"][i] + ".png",
          ),
        });
    }
    console.log("Concurrent drawings synchronized and saved");
    const phoneID = await phone.evaluate(() => client);
    await phone.context().setOffline(true);
    await host.waitForFunction((id) => !peers["guest-" + id], phoneID, {
      timeout: 12000,
    });
    await phone.waitForFunction(() =>
      document.querySelector("#status").textContent.includes("Sin conexión"),
    );
    await Promise.all([stroke(phone, 250), stroke(host, 510)]);
    await phone.context().setOffline(false);
    await converge(5);
    console.log("Offline changes merged");
    await tablet.getByRole("button", { name: "Nota", exact: true }).tap();
    await tablet.touchscreen.tap(399, 404);
    await tablet.locator("textarea").fill("Colaboración");
    await tablet.getByRole("button", { name: "Aceptar" }).click();
    await converge(6);
    assert.ok(
      await phone.evaluate(() =>
        Object.values(objects).some((o) => o.text === "Colaboración"),
      ),
    );
    await host.locator("#undo").click();
    await converge(5);
    assert.ok(
      await tablet.evaluate(() =>
        Object.values(objects).some((o) => o.text === "Colaboración"),
      ),
    );
    await host.locator("#redo").click();
    await converge(6);
    console.log("Touch note, local undo and redo preserved remote edits");
    for (const p of [host, tablet]) {
      await p.evaluate(() => {
        const k = Object.keys(objects).find(
          (k) => objects[k].text === "Colaboración",
        );
        editText(objects[k], k);
      });
    }
    await host.locator("textarea").fill("Antes Colaboración");
    await tablet.locator("textarea").fill("Colaboración después");
    for (const p of [host, tablet])
      await p.getByRole("button", { name: "Aceptar" }).click();
    for (const page of pages)
      await page.waitForFunction(
        () =>
          Object.values(objects).some(
            (o) => o.text === "Antes Colaboración después",
          ),
        null,
        { timeout: 6000 },
      );
    await converge(6);
    console.log("Concurrent prefix and suffix survived the text merge");
    async function option(label) {
      await phone.locator("#options").click();
      await phone.getByRole("button", { name: label, exact: true }).click();
    }
    await host.setViewportSize({ width: 1440, height: 560 });
    await host.mouse.move(430, 291);
    await host.mouse.wheel(0, -310);
    await host.waitForFunction(() => view.z > 1);
    const presented = await host.evaluate(() => view);
    await option("Seguir al anfitrión");
    for (const [width, height] of [
      [390, 780],
      [780, 390],
      [390, 780],
    ]) {
      await phone.setViewportSize({ width, height });
      await phone.waitForFunction(
        (p) =>
          view.x === p.x &&
          view.y === p.y &&
          Math.abs(
            view.z - p.z * Math.min(innerWidth / 1440, innerHeight / 560),
          ) < 1e-6,
        presented,
        { timeout: 5000 },
      );
    }
    await option("Dejar de seguir");
    const own = await phone.evaluate(() => view);
    await host.locator("#zoomIn").click();
    await phone.waitForFunction(
      (z) => Object.values(peers).some((p) => p.host && p.view.z > z),
      presented.z,
    );
    assert.deepEqual(await phone.evaluate(() => view), own);
    console.log("Follow adapts to rotation and releases control");
    await phone.context().setOffline(true);
    await phone.waitForFunction(() =>
      document.querySelector("#status").textContent.includes("Sin conexión"),
    );
    for (const [label, signature] of [
      ["PNG", "89504e470d0a1a0a"],
      ["PDF", "25504446"],
      ["Archivo editable", null],
    ]) {
      const ready = phone.waitForEvent("download");
      await option(label);
      const file = await ready;
      const bytes = await require("node:fs/promises").readFile(
        await file.path(),
      );
      if (signature)
        assert.ok(bytes.toString("hex", 0, 8).startsWith(signature));
      else {
        assert.ok(file.suggestedFilename().endsWith(".ycanvas"));
        assert.deepEqual(
          JSON.parse(bytes).objects,
          await phone.evaluate(() => objects),
        );
      }
    }
    console.log("Offline PNG, PDF and editable downloads checked");
    await phone.context().setOffline(false);
    await phone.locator("#options").click();
    const downloading = phone.waitForEvent("download");
    await phone.getByText("SVG", { exact: true }).click();
    const download = await downloading;
    const svg = await require("node:fs/promises").readFile(
      await download.path(),
      "utf8",
    );
    assert.match(svg, /<path[^>]*\bd=["'][^"']+["']/);
    console.log("Mobile SVG download includes vector paths");
    await command("revoke");
    const next = await command("share");
    assert.ok(next !== url);
    await tablet.waitForFunction(
      () =>
        revoked ||
        document.querySelector("#status").textContent.includes("Sin conexión"),
    );
    await phone.waitForFunction(
      () =>
        revoked ||
        document.querySelector("#status").textContent.includes("Sin conexión"),
    );
    const stale = await open(next.split("#")[0] + new URL(url).hash, 390);
    await stale.waitForFunction(() => revoked);
    for (const p of pages) {
      const clipped = await p
        .locator("#tools button")
        .evaluateAll((buttons) =>
          buttons
            .filter((b) => b.scrollWidth > b.clientWidth + 1)
            .map((b) => b.textContent),
        );
      assert.deepEqual(clipped, [], "Tool labels must fit their buttons");
    }
    assert.deepEqual(errors, []);
    console.log("Revocation and stale token checked");
  } finally {
    proc.stdin.end();
    await browser.close();
    if (errors.length) console.error(errors);
  }
}
test().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
