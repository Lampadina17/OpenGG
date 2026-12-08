const {test} = require("node:test");
const assert = require("node:assert/strict");
const {loadFrontend} = require("./helpers.cjs");

function tabHarness(invoke) {
    function node(id = "") {
        return {
            id, dataset: {}, attributes: {}, children: [], events: {}, hidden: false,
            setAttribute(k, v) { this.attributes[k] = v; },
            getAttribute(k) { return this.attributes[k]; },
            removeAttribute(k) { delete this.attributes[k]; },
            addEventListener(k, fn) { this.events[k] = fn; },
            dispatchEvent(event) { return this.events[event.type]?.(event); },
            replaceChildren(...children) { this.children = children; },
            contains() { return false; },
            focus() {},
        };
    }
    const tabs = ["monitor", "profile"].map((mode) => {
        const tab = node();
        tab.dataset.oledView = mode;
        tab.setAttribute("aria-controls", `oled-view-${mode}`);
        tab.setAttribute("aria-selected", String(mode === "monitor"));
        return tab;
    });
    const ids = Object.fromEntries([
        "oled-view-monitor", "oled-view-profile", "stats-screen", "stats-screen-tabs",
        "stats-preview-panel", "oled-mode-error", "page-oled",
    ].map((id) => [id, node(id)]));
    ids["oled-view-profile"].hidden = true;
    ids["oled-mode-error"].hidden = true;
    ids["page-oled"].classList = {contains: () => false};
    Object.assign(ids["stats-screen"], {
        value: "auto", disabled: true, options: [
            {value: "auto", textContent: "Auto"},
            {value: "UPDATE-GPU-STATS", textContent: "GPU"},
            {value: "UPDATE-CPU-STATS", textContent: "CPU"},
            {value: "UPDATE-RAM-STATS", textContent: "RAM"},
            {value: "UPDATE-TEMP-STATS", textContent: "Temperature"},
        ],
    });
    const documentEvents = {};
    const observers = new Map();
    const document = {
        querySelectorAll: () => tabs,
        getElementById: (id) => ids[id],
        createElement: () => node(),
        dispatchEvent(event) { documentEvents[event.type]?.(event); },
        addEventListener(type, fn) { documentEvents[type] = fn; },
    };
    loadFrontend("oled/tabs.js", {
        document, window: {__TAURI__: {core: {invoke}}},
        Event: class { constructor(type) { this.type = type; } },
        MutationObserver: class {
            constructor(callback) { this.callback = callback; }
            observe(target) { observers.set(target, this.callback); }
        },
    });
    return {tabs, ids, document, observers};
}

test("Image and Monitor switch physical mode, not just visible panels", async () => {
    const calls = [];
    const {tabs, ids} = tabHarness(async (command, args) => {
        calls.push([command, args.mode]);
    });
    await tabs[1].events.click();
    assert.deepEqual(calls[0], ["set_oled_mode", "profile"]);
    assert.equal(ids["oled-view-monitor"].hidden, true);
    assert.equal(ids["oled-view-profile"].hidden, false);
    await tabs[0].events.click();
    assert.deepEqual(calls[1], ["set_oled_mode", "monitor"]);
    assert.equal(ids["oled-view-profile"].hidden, true);
    assert.equal(ids["oled-view-monitor"].hidden, false);
});

test("a rejected or pending mode change cannot falsely activate Image", async () => {
    let reject;
    const {tabs, ids} = tabHarness(() => new Promise((_resolve, fail) => { reject = fail; }));
    const pending = tabs[1].events.click();
    assert.equal(ids["oled-view-profile"].hidden, true);
    assert.ok(tabs.every((tab) => tab.disabled));
    reject(new Error("Daemon unavailable"));
    await pending;
    assert.equal(ids["oled-view-profile"].hidden, true);
    assert.equal(ids["oled-view-monitor"].hidden, false);
    assert.equal(ids["oled-mode-error"].hidden, false);
    assert.match(ids["oled-mode-error"].textContent, /Daemon unavailable/);
    assert.ok(tabs.every((tab) => !tab.disabled));
});

test("image uploads block competing mode changes", async () => {
    let calls = 0;
    const {tabs, document} = tabHarness(async () => { calls++; });
    document.dispatchEvent({type: "oledimagebusy", detail: true});
    await tabs[1].events.click();
    assert.equal(calls, 0);
    document.dispatchEvent({type: "oledimagebusy", detail: false});
    await tabs[1].events.click();
    assert.equal(calls, 1);
});

test("opening OLED restores Image mode from the daemon without changing it", async () => {
    const calls = [];
    const {tabs, ids, observers} = tabHarness(async (command) => {
        calls.push(command);
        return {mode: "profile", screen: "auto"};
    });
    const page = ids["page-oled"];
    page.classList.contains = () => true;
    await observers.get(page)();
    assert.deepEqual(calls, ["oled_mode"]);
    assert.equal(tabs[1].getAttribute("aria-selected"), "true");
    assert.equal(ids["oled-view-profile"].hidden, false);
});

test("a failed screen write keeps the previous selection and reports the error", async () => {
    let reject;
    const {ids, tabs} = tabHarness(() => new Promise((_resolve, fail) => { reject = fail; }));
    const source = ids["stats-screen"];
    source.disabled = false;
    source.dispatchEvent({type: "change"});
    const button = ids["stats-screen-tabs"].children.find((button) => button.dataset.screen === "UPDATE-CPU-STATS");
    const pending = button.events.click();
    assert.equal(source.value, "auto");
    assert.ok(tabs.every((tab) => tab.disabled));
    reject(new Error("Daemon unavailable"));
    await pending;
    assert.equal(source.value, "auto");
    assert.equal(ids["oled-mode-error"].hidden, false);
    assert.ok(tabs.every((tab) => !tab.disabled));
});
