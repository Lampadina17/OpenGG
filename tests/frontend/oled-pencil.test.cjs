const {test} = require("node:test");
const assert = require("node:assert/strict");
const {loadFrontend} = require("./helpers.cjs");

function pencilTools() {
    return loadFrontend("oled/pencil.js", {}, "OledPencil");
}

function harness(value = false, commit) {
    const events = {};
    const captured = new Set();
    const original = {pixels: Array(128 * 40).fill(value)};
    const writes = [], previews = [], busy = [], errors = [];
    const canvas = {
        width: 128, height: 40, inert: false,
        getBoundingClientRect: () => ({left: 10, top: 20, width: 512, height: 160}),
        addEventListener(type, fn) { events[type] = fn; },
        setPointerCapture(id) { captured.add(id); },
        hasPointerCapture(id) { return captured.has(id); },
        releasePointerCapture(id) { captured.delete(id); },
    };
    const pencil = pencilTools().attach(canvas, {
        image: () => original,
        preview: (pixels) => previews.push(pixels?.slice()),
        commit: async (pixels) => {
            writes.push(pixels);
            if (commit) await commit(pixels);
            original.pixels = pixels;
        },
        drawing: (active) => busy.push(active),
        onError: (error) => errors.push(error),
    });
    const event = (x, y, extra = {}) => ({
        clientX: 10 + x * 4 + 2, clientY: 20 + y * 4 + 2,
        pointerId: 1, button: 0, isPrimary: true, preventDefault() {}, ...extra,
    });
    return {events, canvas, writes, previews, busy, errors, original, pencil, event, captured};
}

test("a fast drag produces an uninterrupted stroke and only one committed bitmap", async () => {
    const h = harness();
    h.events.pointerdown(h.event(0, 0));
    h.events.pointermove(h.event(127, 39));
    assert.equal(h.writes.length, 0);
    assert.ok(h.previews.at(-1).filter(Boolean).length >= 128);
    assert.equal(h.original.pixels.some(Boolean), false);
    await h.events.pointerup(h.event(127, 39));
    assert.equal(h.writes.length, 1);
    assert.equal(h.writes[0][0], true);
    assert.equal(h.writes[0][5119], true);
    assert.deepEqual(h.busy, [true, false]);
    assert.equal(h.captured.size, 0);
});

test("cancellation and lost capture roll back the draft without a device write", () => {
    for (const type of ["pointercancel", "lostpointercapture"]) {
        const h = harness();
        h.events.pointerdown(h.event(0, 0));
        h.events.pointermove(h.event(5, 5));
        h.events[type](h.event(5, 5));
        assert.equal(h.writes.length, 0);
        assert.equal(h.previews.at(-1), undefined);
        assert.equal(h.original.pixels.some(Boolean), false);
        assert.equal(h.captured.size, 0);
    }
});

test("read-only canvases and unrelated pointers cannot draw", async () => {
    const h = harness();
    h.canvas.inert = true;
    h.events.pointerdown(h.event(0, 0));
    assert.equal(h.previews.length, 0);
    h.canvas.inert = false;
    h.events.pointerdown(h.event(0, 0));
    h.events.pointermove(h.event(10, 10, {pointerId: 2}));
    await h.events.pointerup(h.event(10, 10, {pointerId: 2}));
    assert.equal(h.writes.length, 0);
    await h.events.pointerup(h.event(0, 0));
    assert.equal(h.writes[0].filter(Boolean).length, 1);
});

test("failed commits preserve the original bitmap and report the error", async () => {
    const h = harness(false, async () => { throw new Error("Write failed"); });
    h.events.pointerdown(h.event(3, 3));
    await h.events.pointerup(h.event(3, 3));
    assert.equal(h.errors.length, 1);
    assert.equal(h.original.pixels.some(Boolean), false);
    assert.equal(h.previews.at(-1), undefined);
});
