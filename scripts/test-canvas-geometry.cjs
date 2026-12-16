// Same Playwright setup as test-canvas.cjs. Only the loopback listener is used.
const { chromium } = require("playwright");
const { spawn } = require("node:child_process");
const { createInterface } = require("node:readline");
const assert = require("node:assert/strict");
async function run() {
  const browser = await chromium.launch({ channel: "chromium" });
  const proc = spawn("target/debug/examples/canvas_test", [], {
    stdio: ["pipe", "pipe", "inherit"],
  });
  try {
    const url = (
      await createInterface({ input: proc.stdout })
        [Symbol.asyncIterator]()
        .next()
    ).value;
    // Check the rendered pixels, not just the recorded coordinates. Intrinsic
    // canvas dimensions must not enlarge the CSS box on a high-DPI display.
    for (const scale of [1, 1.25, 1.5, 2, 3]) {
      const page = await browser.newPage({
        viewport: { width: 937, height: 681 },
        deviceScaleFactor: scale,
      });
      await page.goto(url);
      await page.waitForFunction(() => rev >= 0);
      const bitmap = await page.evaluate(() => {
        draw();
        const observer = new MutationObserver(() => {});
        observer.observe(c, { attributeFilter: ["width", "height"] });
        draw();
        const resets = observer.takeRecords().length;
        observer.disconnect();
        return [c.width, c.height, resets];
      });
      assert.deepEqual(bitmap, [Math.round(937 * scale), Math.round(681 * scale), 0]);
      for (const zoom of [0.65, 1, 2.25]) {
        await page.evaluate((zoom) => {
          grid = false;
          view = { x: 137, y: -83, z: zoom };
          $("size").value = 8;
          draw();
        }, zoom);
        await page.mouse.move(227, 250);
        await page.mouse.down();
        await page.mouse.move(405, 345, { steps: 8 });
        await page.mouse.up();
        await page.waitForFunction(() => list().length === 1 && !ops.length);
        const check = await page.evaluate(() => {
          const rect = c.getBoundingClientRect();
          const pixel = (x, y) =>
            ctx.getImageData(
              Math.floor(((x - rect.left) * c.width) / rect.width),
              Math.floor(((y - rect.top) * c.height) / rect.height),
              1,
              1,
            ).data[3];
          return [
            rect.width,
            rect.height,
            pixel(227, 250) > 0,
            pixel(405, 345) > 0,
            pixel(227, 290) === 0,
          ];
        });
        assert.deepEqual(
          check,
          [937, 681, true, true, true],
          `scale ${scale} zoom ${zoom}`,
        );
        await page.locator("#undo").click();
        await page.waitForFunction(() => list().length === 0 && !ops.length);
      }
      await page.close();
    }
    console.log(
      "Ink aligns at both endpoints for 15 zoom and DPI combinations",
    );
    const screen = await browser.newPage({
      viewport: { width: 1200, height: 820 },
    });
    const errors = [];
    screen.on("pageerror", (e) => errors.push(e.message));
    await screen.goto(url);
    await screen.waitForFunction(() => rev >= 0);
    const checks = await screen.evaluate(() => {
      const a = create({
        x: -300,
        y: -50,
        w: 100,
        h: 100,
        type: "Rectángulo",
        color: "#123456",
        fill: "#eefefe",
        text: "Inicio",
      });
      const b = create({
        x: 200,
        y: -50,
        w: 100,
        h: 100,
        type: "Óvalo",
        color: "#123456",
        text: "Término",
      });
      const k = create({
        x: -200,
        y: 0,
        w: 400,
        h: 0,
        type: "Flecha",
        start: a,
        end: b,
        size: 3,
        color: "#112233",
      });
      const test = {};
      test.anchor = endpoints(objects[k])[0].x === -200;
      commit([[a, { angle: 90, w: 150, x: -325 }]]);
      test.rotated = Math.abs(endpoints(objects[k])[0].x + 200) < 0.001;
      commit([[b, { x: 100 }]]);
      test.moved = endpoints(objects[k])[1].x === 100;
      commit([[b, null]]);
      test.detached =
        objects[k].end === null && endpoints(objects[k])[1].x === 100;
      reverse(historyStack, future);
      test.restored = objects[k].end === b && objects[b].x === 100;
      for (const [i, type] of pens.entries())
        create({
          x: i * 60 - 230,
          y: 120,
          w: 40,
          h: 30,
          type,
          points: [
            [0, 0, 1],
            [0.5, 1, 0.75],
            [1, 0, 1],
          ],
          size: 4,
          color: "#254039",
        });
      create({
        type: "Escena",
        text: "Vista A",
        view: { x: 200, y: 0, z: 1.25 },
      });
      create({
        type: "Escena",
        text: "Vista B",
        view: { x: -200, y: 0, z: 2 },
      });
      const svg = new DOMParser().parseFromString(
        vectorSvg(bounds(list())),
        "image/svg+xml",
      );
      test.inks = svg.querySelectorAll("path").length >= pens.length + 3;
      test.text = svg.querySelectorAll("text").length === 2;
      test.noControls =
        !svg.querySelector("parsererror") &&
        !svg.documentElement.textContent.includes("Vista A");
      choose("Seleccionar");
      return test;
    });
    for (const [name, ok] of Object.entries(checks)) assert.ok(ok, name);
    await screen.mouse.move(750, 410);
    await screen.mouse.down();
    await screen.mouse.move(810, 413);
    assert.equal(await screen.evaluate(() => gesture.guides.y), 0);
    await screen.mouse.up();
    // Exercise an actual upload, then reload without access to the source.
    const attachment = Buffer.from("contenido de prueba");
    await screen.locator("#file").setInputFiles({
      name: "archivo.xyz",
      mimeType: "application/octet-stream",
      buffer: attachment,
    });
    await screen.waitForFunction(() =>
      Object.values(objects).some((o) => o.text === "archivo.xyz"),
    );
    const download = screen.waitForEvent("download");
    await screen.evaluate(() => edit());
    await screen.getByText("Descargar adjunto", { exact: true }).click();
    assert.deepEqual(
      await require("node:fs/promises").readFile(await (await download).path()),
      attachment,
    );
    const checks2 = await screen.evaluate(() => {
      const note = create({
        type: "Nota",
        text: "á\nñ",
        x: -20,
        y: 20,
        w: 200,
        h: 100,
        color: "#123456",
      });
      const box = create({
        type: "Rectángulo",
        x: 80,
        y: 80,
        w: 60,
        h: 60,
        color: "#123456",
      });
      const action = (label) => {
        edit();
        const btn = [...panel.querySelectorAll("button")].find(
          (b) => b.textContent === label,
        );
        if (!btn) throw Error(label);
        btn.click();
      };
      selection = [note];
      for (const button of [
        "Negrita",
        "Cursiva",
        "Tipografía",
        "Alinear texto",
        "Relleno",
        "Viñetas",
        "Copiar estilo",
      ])
        action(button);
      selection = [box];
      action("Aplicar estilo");
      const style =
        objects[box].bold &&
        objects[box].italic &&
        objects[box].font === "serif" &&
        objects[note].text === "• á\n• ñ";
      selection = [note, box];
      action("Agrupar");
      const group = objects[note].group === objects[box].group;
      action("Bloquear");
      action("Eliminar");
      const locked = !!objects[note] && !!objects[box];
      action("Desbloquear");
      action("Separar");
      action("Copiar");
      const count = list().length;
      action("Pegar");
      const paste = list().length === count + 2;
      reverse(historyStack, future);
      return { style, group, locked, paste, undo: list().length === count };
    });
    for (const [name, ok] of Object.entries(checks2)) assert.ok(ok, name);
    await screen.waitForFunction(() => !ops.length);
    const before = await screen.evaluate(() => objects);
    await screen.reload();
    await screen.waitForFunction(() => rev >= 0);
    assert.deepEqual(await screen.evaluate(() => objects), before);
    for (const [i, width] of [390, 820].entries()) {
      await screen.setViewportSize({ width, height: 780 });
      await screen.locator("#options").click();
      await screen
        .getByText("▣ Vista " + (i ? "B" : "A"), { exact: true })
        .click();
      assert.equal(await screen.evaluate(() => view.x), i ? -200 : 200);
      await screen.locator("#fit").click();
      assert.ok(
        await screen.evaluate(() =>
          list().every(
            (k) =>
              Math.abs((center(objects[k]).x - view.x) * view.z) <
              innerWidth / 2,
          ),
        ),
      );
    }
    const cdp = await screen.context().newCDPSession(screen);
    await cdp.send("Emulation.setTouchEmulationEnabled", {
      enabled: true,
      maxTouchPoints: 5,
    });
    const n = await screen.evaluate(() => {
      choose("Pluma");
      return list().length;
    });
    const touch = (type, points) =>
      cdp.send("Input.dispatchTouchEvent", {
        type,
        touchPoints: points.map((x, id) => ({ x, y: 390, id })),
      });
    const z = await screen.evaluate(() => view.z);
    await touch("touchStart", [230, 420]);
    await touch("touchMove", [190, 460]);
    await touch("touchEnd", []);
    assert.ok((await screen.evaluate(() => view.z)) > z);
    await touch("touchStart", [320]);
    await touch("touchCancel", []);
    assert.equal(await screen.evaluate(() => list().length), n);
    await screen.evaluate(() => {
      stylus = true;
    });
    await touch("touchStart", [320]);
    await touch("touchMove", [390]);
    await touch("touchEnd", []);
    assert.equal(await screen.evaluate(() => list().length), n);
    for (const [type, x, force] of [
      ["mousePressed", 210, 0.2],
      ["mouseMoved", 250, 0.85],
      ["mouseReleased", 265, 0],
    ])
      await cdp.send("Input.dispatchMouseEvent", {
        type,
        x,
        y: 415,
        button: "left",
        buttons: force ? 1 : 0,
        pointerType: "pen",
        force,
      });
    await screen.waitForFunction(
      (n) => list().length === n + 1 && !ops.length,
      n,
      { timeout: 5000 },
    );
    assert.ok(
      await screen.evaluate(
        () => new Set(objects[list().at(-1)].points.map((p) => p[2])).size >= 2,
      ),
    );
    console.log(
      "Attachment, formatting, locking, grouped undo, pinch, cancellation and emulated pressure OK",
    );
    assert.deepEqual(errors, []);
    console.log(
      "Anchors, deletion, undo, eight inks, SVG, guides, scenes, fit and persistence OK",
    );
  } finally {
    proc.stdin.end();
    await browser.close();
  }
}
run().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
