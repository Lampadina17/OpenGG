const {test} = require("node:test");
const assert = require("node:assert/strict");
const {loadFrontend} = require("./helpers.cjs");

function harness({launchError = null, activation = null, openWebsite = null} = {}) {
    const calls = [], prompts = [], events = {}, timers = new Map();
    let counter = 0, visible = false;
    const node = () => ({
        hidden: false, disabled: false, textContent: "", title: "", events: {}, open: false, focused: false,
        addEventListener(type, fn) { this.events[type] = fn; },
        attributes: {},
        setAttribute(key, value) { this.attributes[key] = value; },
        focus() { this.focused = true; },
        showModal() { assert.equal(this.open, false); this.open = true; },
        close() { this.open = false; this.events.close?.(); },
        getBoundingClientRect() { return {left: 10, top: 20, right: 450, bottom: 400}; },
    });
    const nodes = Object.fromEntries([
        "page-oled", "stats-screen", "stats-oled", "stats-status", "oled-view-monitor",
        "cpu-sensor-setup", "enable-cpu-sensors",
        "cpu-setup-dialog", "cpu-setup-dialog-title", "cpu-setup-dialog-message",
        "cpu-setup-dialog-note", "cpu-setup-dialog-ok", "cpu-setup-dialog-close",
        "cpu-sensor-task-row", "cpu-sensor-task", "cpu-sensor-task-note",
    ].map((id) => [id, node()]));
    nodes["cpu-sensor-task-row"].classList = {toggle() {}, add() {}};
    nodes["page-oled"].classList = {contains: () => visible};
    nodes["stats-screen"].value = "auto";
    nodes["stats-screen"].replaceChildren = (...options) => { nodes["stats-screen"].options = options; };
    Object.assign(nodes["stats-oled"], {
        width: 128, height: 40,
        getContext: () => ({
            clearRect() {},
            createImageData: () => ({data: new Uint8ClampedArray(128 * 40 * 4)}),
            putImageData() {},
        }),
    });
    const snapshot = {
        width: 128, height: 40, frames: [], warnings: ["CPU temperature unavailable"],
        cpu_setup_needed: true, cpu_sensor_state: "helper_unavailable",
    };
    loadFrontend("oled/monitor.js", {
        document: {
            hidden: false, getElementById: (id) => nodes[id],
            addEventListener(type, fn) { events[type] = fn; },
        },
        window: {__TAURI__: {
            dialog: {confirm: async (message) => {
                prompts.push(message);
                throw new Error("CPU setup must not open native dialogs");
            }},
            core: {invoke: async (command, args) => {
                calls.push({command, args});
                if (command === "system_monitor_snapshot") return snapshot;
                if (command === "oled_display_snapshot") return null;
                if (command === "cpu_sensor_task") return "off";
                if (command === "open_pawnio_website") {
                    if (openWebsite) await openWebsite();
                    return;
                }
                assert.equal(command, "enable_cpu_sensors");
                if (launchError) throw new Error(launchError);
                if (activation) await activation();
            }},
        }},
        MutationObserver: class {observe() {}},
        Option: function(text, value) { this.text = text; this.value = value; },
        Date,
        setTimeout(fn, delay) { const id = ++counter; timers.set(id, {fn, delay}); return id; },
        clearTimeout(id) { timers.delete(id); },
    });
    async function flush() { for (let i = 0; i < 10; i++) await Promise.resolve(); }
    return {
        nodes, snapshot, calls, prompts,
        setLaunchError(value) { launchError = value; },
        async open() { visible = true; events.oledviewchange(); await flush(); },
        async tick(delay) {
            const entry = [...timers].find(([, timer]) => timer.delay === delay);
            assert.ok(entry, `Missing ${delay}ms timer`);
            timers.delete(entry[0]); entry[1].fn(); await flush();
        },
    };
}

test("sampling never launches setup or requests elevation automatically", async () => {
    const h = harness();
    await h.open();
    assert.equal(h.nodes["cpu-sensor-setup"].hidden, false);
    assert.ok(h.calls.every(({command}) => command !== "enable_cpu_sensors"));
});

test("missing PawnIO opens a WebView popup, never a Windows dialog or an automatic browser", async () => {
    const message = "Download and manually install the latest version of PawnIO from https://pawnio.eu/, then try again.";
    const h = harness({launchError: message});
    await h.open();
    await h.nodes["enable-cpu-sensors"].events.click();
    assert.equal(h.nodes["stats-status"].textContent, message);
    assert.equal(h.nodes["stats-status"].hidden, true);
    assert.equal(h.nodes["stats-status"].attributes.role, "alert");
    assert.equal(h.nodes["enable-cpu-sensors"].disabled, false);
    assert.equal(h.prompts.length, 0);
    assert.equal(h.nodes["cpu-setup-dialog"].open, true);
    assert.equal(h.nodes["cpu-setup-dialog-title"].textContent, "PawnIO setup required");
    assert.equal(h.nodes["cpu-setup-dialog-message"].textContent, message);
    assert.equal(h.calls.filter(({command}) => command === "open_pawnio_website").length, 0);
    await h.tick(250);
    await h.tick(1000);
    assert.equal(h.nodes["stats-status"].textContent, message);
    assert.equal(h.nodes["stats-status"].hidden, true);
    h.nodes["cpu-setup-dialog-close"].events.click();
    assert.equal(h.nodes["cpu-setup-dialog"].open, false);
    assert.equal(h.nodes["stats-status"].hidden, false);
    assert.equal(h.nodes["stats-status"].textContent, message);
    assert.equal(h.nodes["enable-cpu-sensors"].focused, true);
    h.setLaunchError(null);
    await h.nodes["enable-cpu-sensors"].events.click();
    assert.equal(h.nodes["stats-status"].textContent, "");
    assert.equal(h.nodes["enable-cpu-sensors"].disabled, true);
});

test("an explicit button click starts setup without a native confirmation dialog", async () => {
    const h = harness();
    await h.open();
    await h.nodes["enable-cpu-sensors"].events.click();
    const launch = h.calls.filter(({command}) => command === "enable_cpu_sensors");
    assert.equal(launch.length, 1);
    assert.equal(launch[0].args.confirmed, true);
    assert.equal(h.prompts.length, 0);
    assert.equal(h.nodes["enable-cpu-sensors"].disabled, true);
    h.snapshot.cpu_setup_needed = false;
    h.snapshot.cpu_sensor_state = "ready";
    h.snapshot.warnings = [];
    await h.tick(1000);
    assert.equal(h.nodes["cpu-sensor-setup"].hidden, true);
});

test("cancelled UAC is shown inline, not reported as a false success", async () => {
    const h = harness({launchError: "Windows cancelled elevation"});
    await h.open();
    await h.nodes["enable-cpu-sensors"].events.click();
    await h.tick(250);
    assert.equal(h.nodes["stats-status"].textContent, "Windows cancelled elevation");
    assert.match(h.nodes["stats-status"].title, /cancelled elevation/);
    assert.equal(h.nodes["enable-cpu-sensors"].disabled, false);
    assert.equal(h.nodes["cpu-setup-dialog-title"].textContent, "CPU sensors unavailable");
    await h.nodes["cpu-setup-dialog-ok"].events.click();
    assert.equal(h.nodes["cpu-setup-dialog"].open, false);
    assert.equal(h.calls.filter(({command}) => command === "open_pawnio_website").length, 0);
});

test("OK opens the official website once and closes the popup without retrying activation", async () => {
    let complete;
    const h = harness({
        launchError: "Download and manually install the latest version of PawnIO.",
        openWebsite: () => new Promise((resolve) => { complete = resolve; }),
    });
    await h.open();
    await h.nodes["enable-cpu-sensors"].events.click();
    const first = h.nodes["cpu-setup-dialog-ok"].events.click();
    await h.nodes["cpu-setup-dialog-ok"].events.click();
    h.nodes["cpu-setup-dialog-close"].events.click();
    assert.equal(h.nodes["cpu-setup-dialog"].open, true);
    assert.equal(h.nodes["cpu-setup-dialog-ok"].disabled, true);
    assert.equal(h.calls.filter(({command}) => command === "open_pawnio_website").length, 1);
    assert.equal(h.calls.filter(({command}) => command === "enable_cpu_sensors").length, 1);
    complete();
    await first;
    assert.equal(h.nodes["cpu-setup-dialog"].open, false);
    assert.equal(h.nodes["enable-cpu-sensors"].focused, true);
    assert.equal(h.prompts.length, 0);
});

test("polling and repeated clicks cannot launch duplicate setup checks", async () => {
    let complete;
    const h = harness({activation: () => new Promise((resolve) => { complete = resolve; })});
    await h.open();
    const first = h.nodes["enable-cpu-sensors"].events.click();
    await h.tick(1000);
    assert.equal(h.nodes["enable-cpu-sensors"].disabled, true);
    await h.nodes["enable-cpu-sensors"].events.click();
    assert.equal(h.calls.filter(({command}) => command === "enable_cpu_sensors").length, 1);
    complete();
    await first;
    assert.equal(h.prompts.length, 0);
});

test("the sensor task is only read when the page opens: setting it up waits for the switch", async () => {
    const h = harness();
    await h.open();
    assert.ok(h.calls.some(({command}) => command === "cpu_sensor_task"));
    assert.ok(h.calls.every(({command}) => command !== "set_cpu_sensor_task"));
    assert.equal(h.nodes["cpu-sensor-task"].checked, false);
});
