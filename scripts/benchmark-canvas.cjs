// Optional experiment. No production dependencies. See docs/canvas-tecnica.md.
const { performance } = require("node:perf_hooks");
const assert = require("node:assert/strict");
const y = require("ywasm");
const a = require("@automerge/automerge");
const { gzipSync } = require("node:zlib");
const sample = Array.from({ length: 40 }, (_, i) =>
  JSON.stringify({
    type: "Pluma",
    x: i,
    y: 0,
    w: 200,
    h: 80,
    size: 4,
    color: "#224538",
    points: Array.from({ length: 250 }, (_, j) => [
      j / 250,
      ((i + j) % 50) / 50,
      1,
    ]),
  }),
);
function measure(label, run) {
  const times = [];
  for (let i = 0; i < 6; i++) {
    const t = performance.now();
    const data = run(i === 0);
    const ms = performance.now() - t;
    if (i > 0) times.push(ms);
    if (i === 5)
      console.log(
        label,
        times.sort((a, b) => a - b)[2].toFixed(1),
        "ms",
        data.length,
        "bytes",
        gzipSync(data).length,
        "gzip",
      );
  }
}
// Each replica creates 20 independent objects while offline, then exchanges
// its updates. Store each stroke as one immutable value on each replica.
measure("JSON", (verify) => {
  const docs = [{}, {}];
  sample.forEach((s, i) => {
    docs[i % 2][i] = JSON.parse(s);
  });
  const bytes = docs.map((d) => JSON.stringify(d));
  const results = docs.map((d, i) =>
    Object.assign(d, JSON.parse(bytes[1 - i])),
  );
  if (verify) assert.deepEqual(results[0], results[1]);
  return Buffer.from(JSON.stringify({ version: 1, objects: docs[0] }));
});
measure("Yrs", (verify) => {
  const docs = [new y.YDoc(), new y.YDoc()];
  const maps = docs.map((d) => d.getMap("objects"));
  sample.forEach((s, i) => maps[i % 2].set(String(i), s));
  const updates = docs.map((d) => y.encodeStateAsUpdate(d));
  docs.forEach((d, i) => y.applyUpdate(d, updates[1 - i]));
  if (verify) assert.deepEqual(maps[0].toJson(), maps[1].toJson());
  const data = y.encodeStateAsUpdate(docs[0]);
  maps.forEach((m) => m.free());
  docs.forEach((d) => d.free());
  return data;
});
measure("Automerge", (verify) => {
  const docs = [a.init(), a.init()];
  sample.forEach((s, i) => {
    docs[i % 2] = a.change(docs[i % 2], (d) => {
      d[i] = new a.ImmutableString(s);
    });
  });
  const updates = docs.map((d) => a.getAllChanges(d));
  const results = docs.map((d, i) => a.applyChanges(d, updates[1 - i])[0]);
  if (verify) assert.deepEqual(a.toJS(results[0]), a.toJS(results[1]));
  return a.save(results[0]);
});
