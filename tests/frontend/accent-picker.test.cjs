const {test} = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// Exercise the colour editor without starting the rest of the desktop app.
function harness(follow = false) {
    const nodes = new Map(), calls = [];
    const node = (id = "") => ({
        id, value: "", style: {}, dataset: {}, attributes: {}, children: [], events: {},
        setAttribute(key, value) { this.attributes[key] = value; },
        removeAttribute(key) { delete this.attributes[key]; },
        addEventListener(type, fn) { this.events[type] = fn; },
        appendChild(child) { this.children.push(child); },
        querySelectorAll() { return this.children; },
    });
    const $ = (id) => {
        if (!nodes.has(id)) nodes.set(id, node(id));
        return nodes.get(id);
    };
    $("editor-palette").appendChild($("editor-accent"));
    const state = {perKeyEditor: true, lighting: {
        follow_accent: follow, color: [12, 34, 56], second: [0, 0, 255],
        effect: "static", speed: 0.5, brightness: 37,
    }};
    const source = fs.readFileSync(path.join(__dirname, "../../src-tauri/frontend/main.js"), "utf8");
    const editor = source.slice(source.indexOf("const EDITOR_COLORS"), source.indexOf("function paintEditorKey"));
    const apply = source.slice(source.indexOf('$("editor-apply").addEventListener'), source.indexOf("/* The on-board OLED."));
    const context = vm.createContext({
        $, state, document: {createElement: () => node()}, editorChanges: new Map(),
        appliedKeyColors: null, drawEffects() {}, drawLighting() {}, say() {},
        hex: (rgb) => "#" + rgb.map(v => v.toString(16).padStart(2, "0")).join(""),
        sameColour: (a, b) => a.toUpperCase() === b.toUpperCase(),
        rgbOf: (value) => [1, 3, 5].map(i => parseInt(value.slice(i, i + 2), 16)),
        invoke: async (command, args) => {
            calls.push({command, args});
            if (command === "system_accent") return [12, 34, 56];
            if (command === "set_follow_accent") {
                return {...state.lighting, follow_accent: args.enabled};
            }
            if (command === "set_lighting") return {...state.lighting, ...args};
            throw new Error(`Unexpected command ${command}`);
        },
    });
    vm.runInContext(editor + apply, context);
    vm.runInContext('setEditorColor("#0C2238", state.lighting.follow_accent); setEditorSecondColor("#0000FF");', context);
    return {$, state, calls, run: code => vm.runInContext(code, context)};
}

test("Windows accent is a colour choice, applied only after explicit Apply", async () => {
    const h = harness();
    await h.$("editor-accent").events.click();
    assert.deepEqual(h.calls.map(c => c.command), ["system_accent"]);
    assert.equal(h.$("editor-accent").attributes["aria-pressed"], "true");
    assert.equal(h.$("editor-perkey").hidden, true);
    assert.equal(h.$("editor-apply").disabled, false);
    await h.$("editor-apply").events.click();
    assert.equal(h.calls[1].command, "set_follow_accent");
    assert.equal(h.calls[1].args.enabled, true);
    assert.equal(h.state.lighting.brightness, 37);
    assert.equal(h.$("editor-apply").disabled, true);
});

test("a fixed colour with the same RGB still exits accent following", async () => {
    const h = harness(true);
    assert.equal(h.$("editor-apply").disabled, true);
    h.run('setEditorColor("#0C2238")');
    assert.equal(h.$("editor-accent").attributes["aria-pressed"], "false");
    assert.equal(h.$("editor-perkey").hidden, false);
    assert.equal(h.$("editor-apply").disabled, false);
    await h.$("editor-apply").events.click();
    assert.deepEqual(h.calls.map(c => c.command), ["set_follow_accent", "set_lighting"]);
    assert.equal(h.calls[0].args.enabled, false);
    assert.equal(h.state.lighting.follow_accent, false);
});

test("reopening or resetting the picker preserves the accent selection without changes", () => {
    const h = harness(true);
    assert.equal(h.$("editor-accent").attributes["aria-pressed"], "true");
    assert.equal(h.$("editor-count").textContent, "No changes");
    assert.equal(h.$("editor-perkey").hidden, true);
    assert.equal(h.calls.length, 0);
});
