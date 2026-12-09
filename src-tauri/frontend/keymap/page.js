/* The Keybind page: the on-board configs of the Apex Pro 2024 and what their keys do.
 *
 * The tabs: Key bindings, Meta bindings, Actuation, Dual actuation, and Rapid Trigger (GG's Dual binding and Dual actuation in one,
 * guided: what a key also sends pressed deeper, then where). All four are read
 * from the config; Key bindings, Meta bindings, the actuation point and dual bindings can be written (each
 * verified byte for byte against GG captures), the rest waits for a GG capture of its own. The selected config is the one the keyboard uses: picking another switches the keyboard to it,
 * as the keyboard's own config key does. Click a key, pick what it sends, Write: the program runs another config
 * for the few seconds the write takes, checks the write by reading it back, then switches back to it. Every
 * check is in the program (apex_pro::gen3::editor, apex_pro::gen3::session). Only the Apex Pro Gen 3 (2024) writes.
 * Uses the globals of main.js: state, invoke, $, say, and the popup of components/confirm.js.
 */
(() => {
    const page = {
        info: null,
        config: 1,            // the config shown: each keyboard keeps its own (configKey)
        // "dual-actuation" was a tab of its own before it joined "dual".
        view: (localStorage.getItem("keymap-view") || "base").replace("dual-actuation", "dual"),
        read: null,           // {config, sha256, keys: Map(hid -> binding), meta, dual, actuation, dualActuation}
        loading: "",          // what the keyboard is doing, while it does it
        failed: null,         // why the last read, switch or write failed
        pending: new Map(),   // hid -> target hid
        pendingMeta: new Map(), // hid -> META action: {kind: "clear"} | {kind: "key" | "media", code}
        pendingActuation: new Map(), // hid -> actuation point in tenths of a millimetre (1..40)
        pendingDual: new Map(), // hid -> {action?: {kind: "clear"} | {kind: "media", code}, tenths?: 1..40}
        pendingRelease: new Map(), // hid -> Rapid Trigger on (true) or off (false)
        selected: null,
        busy: false,
        note: "",             // the outcome of the last write
    };

    const configs = () => page.info?.configs || 5;
    const canWrite = () => !!page.info?.write;

    const capOf = (hid) => {
        for (const row of state.board?.rows || []) {
            for (const key of row.keys) if (key.hid === hid && key.label) return key.label;
        }
        return nameOf(hid);
    };

    const nameOf = (hid) => {
        const target = page.info?.targets.find((t) => t.hid === hid);
        if (target) return target.name;
        return "0x" + hid.toString(16).toUpperCase().padStart(2, "0");
    };

    const originalOf = (hid) => page.read?.keys.get(hid)?.codes[0];

    /* What a key sends: the change not written yet, or what the config holds. */
    const sendsOf = (hid) => {
        if (page.pending.has(hid)) return page.pending.get(hid);
        const binding = page.read?.keys.get(hid);
        return binding && binding.editable ? binding.codes[0] : null;
    };

    /* The plain keys of the config that do not send themselves, counting the changes not written yet. */
    const remappedKeys = () => !page.read ? [] : [...page.read.keys.values()]
        .filter((b) => b.editable && sendsOf(b.hid) !== b.hid)
        .map((b) => b.hid);

    const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

    /* ----- The META layer ----- */

    const mediaName = (code) => page.info?.media?.find((m) => m.code === code)?.name || `Media 0x${code.toString(16)}`;

    /* What a key does with META held, as the config holds it: null when it is one of GG's own META actions
       (brightness, profile, ...), which the page leaves alone. */
    function metaHeld(hid) {
        const entry = page.read?.meta.get(hid);
        if (!entry || !entry.editable) return null;
        if (entry.function === 0) return {kind: "clear"};
        return {kind: entry.function === 0x61 ? "media" : "key", code: entry.codes[0]};
    }

    const metaOf = (hid) => page.pendingMeta.get(hid) || metaHeld(hid);
    const sameAction = (a, b) => !!a && !!b && a.kind === b.kind && (a.kind === "clear" || a.code === b.code);
    const actionName = (action) => !action ? "" : action.kind === "clear" ? "Nothing"
        : action.kind === "media" ? mediaName(action.code) : longName(action.code);
    const metaEditable = (hid) => canWrite() && !!metaHeld(hid);
    const changeCount = () => page.pending.size + page.pendingMeta.size + page.pendingActuation.size + page.pendingDual.size
        + page.pendingRelease.size;

    /* ----- The actuation point ----- */

    const tenthsText = (tenths) => `${(tenths / 10).toFixed(1)} mm`;
    /* GG's default actuation point: what every key of a new config holds, and what GG's reset writes. */
    const ACTUATION_DEFAULT = 18;
    /* The keys whose actuation point is not the default, counting the changes not written yet. */
    const deepKeys = () => !page.read ? [] : [...page.read.actuation.entries()]
        .filter(([hid, entry]) => entry.in_all && actuationOf(hid) !== ACTUATION_DEFAULT)
        .map(([hid]) => hid);
    const actuationEditable = (hid) => canWrite() && !!page.read?.actuation.get(hid)?.editable;
    /* The point the config holds, in tenths; null when its raw values are not one of GG's steps. */
    const actuationHeld = (hid) => page.read?.actuation.get(hid)?.tenths_mm ?? null;
    const actuationOf = (hid) => page.pendingActuation.get(hid) ?? actuationHeld(hid);

    function setActuation(hid, tenths) {
        if (tenths === actuationHeld(hid)) page.pendingActuation.delete(hid);
        else page.pendingActuation.set(hid, tenths);
        page.note = "";
    }

    /* The Key panel on the Actuation tab: a slider of GG's 40 steps, 0.1 to 4.0 mm. */
    function drawActuationKey(hid) {
        $("keymap-actuation-edit").hidden = false;
        $("keymap-key-empty").hidden = true;
        $("keymap-key-hint").textContent = capOf(hid);
        $("keymap-actuation-label").textContent = `${capOf(hid)} fires at`;
        const tenths = actuationOf(hid);
        const range = $("keymap-actuation");
        range.value = String(tenths ?? 18);
        range.disabled = page.busy;
        $("keymap-actuation-value").textContent = tenths == null ? "Custom" : tenthsText(tenths);
        const undo = $("keymap-actuation-undo");
        undo.hidden = !page.pendingActuation.has(hid);
        undo.disabled = page.busy;
        const held = actuationHeld(hid);
        undo.title = held == null ? "Back to what the config holds" : `Back to ${tenthsText(held)}, as the config holds it`;
        const reset = $("keymap-actuation-default");
        reset.hidden = tenths === ACTUATION_DEFAULT;
        reset.disabled = page.busy;
        reset.title = `${capOf(hid)} fires at ${tenthsText(ACTUATION_DEFAULT)} again, GG's default`;
        const all = $("keymap-actuation-all");
        all.disabled = page.busy || tenths == null;
        all.title = tenths == null ? "" : `Every key with an analog switch fires at ${tenthsText(tenths)}`;
    }

    /* The Key panel on the Rapid Trigger tab: what it does, the switch of the key picked on the board, and every key
       at once. Picking a key only selects it: the switch changes it. */
    function drawRapidKey(hid) {
        $("keymap-rapid-edit").hidden = false;
        $("keymap-key-empty").hidden = true;
        const known = hid !== null && rapidEditable(hid);
        $("keymap-key-hint").textContent = known ? capOf(hid) : "Click a key on the board";
        $("keymap-rt-row").hidden = !known;
        if (known) {
            const on = rapidOf(hid);
            const rt = $("keymap-rt");
            rt.checked = on;
            rt.disabled = page.busy;
            $("keymap-rt-label").textContent = `Rapid Trigger on ${capOf(hid)}`;
            const sensitivity = page.read.actuation.get(hid)?.rapid_trigger;
            $("keymap-rt-sensitivity").textContent = on && sensitivity >= 1 && sensitivity <= 40
                ? ` · sensitivity ${tenthsText(sensitivity)}` : "";
        }
        const keys = [...page.read.actuation].filter(([, entry]) => entry.release_in_all).map(([hid]) => hid);
        const allOn = $("keymap-rt-all-on");
        allOn.disabled = page.busy || keys.every((hid) => rapidOf(hid));
        allOn.title = "Every key with an analog switch, as GG's own \"all keys\" (LWin included)";
        const allOff = $("keymap-rt-all-off");
        allOff.disabled = page.busy || keys.every((hid) => !rapidOf(hid));
        allOff.title = allOn.title;
    }

    /* ----- The dual binding: what a key sends at its second actuation point, and where that point is ----- */

    /* GG's starting point for a new second point is not known: the page proposes 3.0 mm, or the deepest step when
       the first point is already that deep. */
    const newSecondPoint = (hid) => ((actuationOf(hid) ?? 18) < 30 ? 30 : 40);
    /* What the key sends at its second point, as the config holds it: null when the entry is not one the page
       rewrites, or the key has no analog switch it may write. */
    function dualHeld(hid) {
        const entry = page.read?.dual.get(hid);
        if (!entry || !entry.editable) return null;
        if (entry.function === 0) return {kind: "clear"};
        return {kind: entry.function === 0x61 ? "media" : "key", code: entry.codes[0]};
    }
    /* The second point the config holds, in tenths; null when it is off. */
    const dualPointHeld = (hid) => {
        const entry = page.read?.dualActuation.get(hid);
        return !entry || entry.off ? null : entry.tenths_mm ?? null;
    };
    const dualOf = (hid) => page.pendingDual.get(hid)?.action || dualHeld(hid);
    const dualPointOf = (hid) => page.pendingDual.has(hid) && "tenths" in page.pendingDual.get(hid)
        ? page.pendingDual.get(hid).tenths
        : dualPointHeld(hid);
    const hasAction = (hid) => (dualOf(hid)?.kind ?? "clear") !== "clear";
    const dualEditable = (hid) => canWrite() && !!dualHeld(hid) && !!page.read?.actuation.get(hid)?.editable;
    /* "B at 3.0 mm", "second point at 3.0 mm" or "nothing", for the Changes panel and the confirmation. */
    const dualText = (hid) => {
        const tenths = dualPointOf(hid);
        if (hasAction(hid)) return `${actionName(dualOf(hid))}${tenths == null ? "" : ` at ${tenthsText(tenths)}`}`;
        return tenths == null ? "nothing" : `second point at ${tenthsText(tenths)}`;
    };

    /* Change the action, the point, or both; a change back to what the config holds is dropped. An action needs a
       second point (GG never stores one without), so the first action on a key brings one. */
    function setDual(hid, change) {
        const next = {...(page.pendingDual.get(hid) || {}), ...change};
        if ("action" in next && sameAction(next.action, dualHeld(hid))) delete next.action;
        const action = next.action || dualHeld(hid);
        const point = "tenths" in next ? next.tenths : dualPointHeld(hid);
        if (action && action.kind !== "clear" && point == null) next.tenths = newSecondPoint(hid);
        if ("tenths" in next && next.tenths === dualPointHeld(hid)) delete next.tenths;
        if (Object.keys(next).length) page.pendingDual.set(hid, next);
        else page.pendingDual.delete(hid);
        page.note = "";
    }

    /* The Key panel of the Dual actuation tab, guided: what the key also sends pressed deeper, then where. A key
       with no action folds the second point away, with Off and "every key". */
    function drawDualKey(hid) {
        $("keymap-edit").hidden = false;
        $("keymap-key-empty").hidden = true;
        $("keymap-key-hint").textContent = capOf(hid);
        $("keymap-key").textContent = `Pressed deeper, ${capOf(hid)} also sends`;
        const action = dualOf(hid);
        const acting = hasAction(hid);
        const target = $("keymap-target");
        target.textContent = "";
        const name = document.createElement("span");
        name.textContent = acting ? actionName(action) : "Nothing";
        const chevron = document.createElement("span");
        chevron.className = "keymap-target-chevron";
        chevron.setAttribute("aria-hidden", "true");
        chevron.textContent = "\u25BE";
        target.append(name, chevron);
        target.disabled = page.busy;
        target.title = "Choose what the key also sends when pressed deeper";
        const tenths = dualPointOf(hid);
        const undo = $("keymap-undo");
        undo.hidden = !page.pendingDual.has(hid);
        undo.disabled = page.busy;
        undo.title = "Back to what the config holds";
        const remove = $("keymap-default");
        remove.textContent = "Remove";
        remove.hidden = !acting && tenths == null;
        remove.disabled = page.busy;
        remove.title = `${capOf(hid)} has no second action and no second point`;

        // With an action the point is part of it; without, it folds away.
        const box = $("keymap-dual-advanced");
        box.hidden = false;
        $("keymap-dual-advanced-summary").hidden = acting;
        if (acting) box.open = true;
        else if (!box.dataset.touched) box.open = tenths != null;
        $("keymap-dual-point-actions").hidden = acting;
        $("keymap-dual-point-label").textContent = acting ? "at" : "Second point";
        const range = $("keymap-dual-point");
        range.value = String(tenths ?? newSecondPoint(hid));
        range.disabled = page.busy;
        $("keymap-dual-point-value").textContent = tenths == null ? "Off" : tenthsText(tenths);
        const first = actuationOf(hid);
        const warning = $("keymap-dual-warning");
        warning.hidden = tenths == null || first == null || tenths > first;
        warning.textContent = `The first point is at ${first == null ? "?" : tenthsText(first)}: a second point at or above it fires together with it.`;
        const off = $("keymap-dual-point-off");
        off.hidden = tenths == null;
        off.disabled = page.busy;
        off.title = `${capOf(hid)} has no second point`;
        const all = $("keymap-dual-point-all");
        all.disabled = page.busy;
        all.title = tenths == null
            ? "Every key without a second action has no second point"
            : `Every key, those with a second action included, also fires at ${tenthsText(tenths)}`;
    }

    function setMeta(hid, action) {
        if (sameAction(action, metaHeld(hid))) page.pendingMeta.delete(hid);
        else page.pendingMeta.set(hid, action);
        page.note = "";
        draw();
    }

    const mm = (entry) => entry.tenths_mm === null || entry.tenths_mm === undefined
        ? `raw ${entry.actuation}`
        : (entry.tenths_mm / 10).toFixed(1);

    /* GG's only two release modes on this keyboard: 0 off, 2 Rapid Trigger (`RT.pcapng`). */
    const RAPID_TRIGGER = 2;
    const rapidHeld = (hid) => page.read?.actuation.get(hid)?.release_mode === RAPID_TRIGGER;
    const rapidOf = (hid) => page.pendingRelease.get(hid) ?? rapidHeld(hid);
    const rapidEditable = (hid) => canWrite() && !!page.read?.actuation.get(hid)?.release_editable;
    /* The keys with Rapid Trigger on in the config (what "Reset to default" turns off). */
    const rapidKeys = () => !page.read ? [] : [...page.read.actuation.keys()].filter((hid) => rapidHeld(hid));
    function setRapid(hid, on) {
        if (!page.read?.actuation.get(hid)?.release_editable) return;
        if (on === rapidHeld(hid)) page.pendingRelease.delete(hid);
        else page.pendingRelease.set(hid, on);
        page.note = "";
    }

    /* The four tabs: what a key shows on the board, what the Key panel says about it, and the legend. */
    const VIEWS = {
        base: {
            legend: [["is-custom", "Remapped"], ["is-pending", "Not written yet"], ["is-locked", "Not editable"]],
            hint() {
                const custom = [...page.read.keys.values()].filter((b) => b.editable && b.codes[0] !== b.hid).length;
                return custom ? plural(custom, "remapped key", "remapped keys") : "No remapped keys";
            },
        },
        meta: {
            legend: [["is-custom", "Has a META action"], ["is-pending", "Not written yet"]],
            key(hid) {
                const entry = page.read.meta.get(hid);
                if (!entry) return null;
                if (page.pendingMeta.has(hid)) {
                    const action = page.pendingMeta.get(hid);
                    return {small: action.kind === "clear" ? "—" : actionName(action), klass: " is-pending"};
                }
                const custom = entry.binding === "custom";
                return {small: custom ? entry.label : null, klass: custom ? " is-custom" : ""};
            },
            details(hid) {
                const entry = page.read.meta.get(hid);
                return [["With META held", entry.binding === "custom" ? entry.label : entry.binding === "self" ? "The key itself" : "Nothing"]];
            },
            note: "One of GG's own META actions: the page leaves it as it is.",
            hint() {
                const n = [...page.read.meta.values()].filter((e) => e.binding === "custom").length;
                return plural(n, "META action", "META actions");
            },
        },
        actuation: {
            legend: [["is-custom", "Not at 1.8 mm"], ["is-pending", "Not written yet"], ["is-locked", "No analog switch"]],
            note: "GG never stores this key's actuation point in the config: it is left as it is.",
            key(hid) {
                const entry = page.read.actuation.get(hid);
                if (!entry) return null;
                if (page.pendingActuation.has(hid)) {
                    return {small: (page.pendingActuation.get(hid) / 10).toFixed(1), klass: " is-pending"};
                }
                return {small: mm(entry), klass: entry.tenths_mm !== ACTUATION_DEFAULT ? " is-custom" : ""};
            },
            details(hid) {
                const entry = page.read.actuation.get(hid);
                const rows = [
                    ["Actuation point", entry.tenths_mm == null ? `raw ${entry.reset} / ${entry.actuation}` : `${mm(entry)} mm`],
                    ["Release", entry.release_name],
                ];
                if (entry.release_mode === RAPID_TRIGGER && entry.rapid_trigger != null) {
                    // GG's scale: 1..40 is 0.1..4.0 mm.
                    rows.push(["Rapid Trigger sensitivity", entry.rapid_trigger >= 1 && entry.rapid_trigger <= 40
                        ? tenthsText(entry.rapid_trigger) : `raw ${entry.rapid_trigger}`]);
                }
                return rows;
            },
            hint() {
                const a = page.read.actuationInfo;
                return a.per_key ? "Per-key actuation" : `Global actuation, level ${a.global_percent}`;
            },
        },
        rapid: {
            legend: [["is-custom", "Rapid Trigger on"], ["is-pending", "Not written yet"], ["is-locked", "No analog switch"]],
            note: "This key holds a release mode GG never writes: it is left as it is.",
            key(hid) {
                const entry = page.read.actuation.get(hid);
                if (!entry) return null;
                const on = rapidOf(hid);
                return {small: on ? "RT" : null, klass: page.pendingRelease.has(hid) ? " is-pending" : on ? " is-custom" : ""};
            },
            details(hid) {
                return [["Release", page.read.actuation.get(hid).release_name]];
            },
            hint() {
                const n = [...page.read.actuation.keys()].filter((hid) => rapidOf(hid)).length;
                return n ? `Rapid Trigger on ${plural(n, "key", "keys")}` : "Rapid Trigger off on every key";
            },
        },
        dual: {
            legend: [["is-custom", "Sends more pressed deeper"], ["is-pending", "Not written yet"], ["is-locked", "No analog switch"]],
            note: "This key's second action is not a single key or media key: the page leaves it as it is.",
            key(hid) {
                const entry = page.read.dual.get(hid);
                if (!entry) return null;
                const tenths = dualPointOf(hid);
                const point = tenths == null ? "" : (tenths / 10).toFixed(1);
                const shown = hasAction(hid) ? `${actionName(dualOf(hid))}${point ? ` ${point}` : ""}` : point || null;
                if (page.pendingDual.has(hid)) return {small: shown || "\u2014", klass: " is-pending"};
                return {small: shown, klass: hasAction(hid) ? " is-custom" : ""};
            },
            details(hid) {
                const entry = page.read.dual.get(hid);
                const point = page.read.dualActuation.get(hid);
                return [
                    ["Pressed deeper it also sends", entry.binding === "custom" ? entry.label : "Nothing"],
                    ["Second point", !point || point.off ? "Off" : point.tenths_mm == null ? `raw ${point.reset} / ${point.actuation}` : `${mm(point)} mm`],
                ];
            },
            hint() {
                const n = [...page.read.dual.values()].filter((e) => e.binding === "custom").length;
                const points = [...page.read.dualActuation.values()].filter((e) => !e.off).length;
                return (n ? plural(n, "second action", "second actions") : "No second actions")
                    + (points ? ` \u00b7 second point on ${plural(points, "key", "keys")}` : "");
            },
        },
    };

    const view = () => VIEWS[page.view] || VIEWS.base;

    /* ----- Drawing ----- */

    function drawTabs() {
        for (const tab of $("keymap-views").querySelectorAll("[data-view]")) {
            const on = tab.dataset.view === page.view;
            tab.setAttribute("aria-selected", String(on));
            tab.tabIndex = on ? 0 : -1;
        }
        const box = $("keymap-configs");
        box.textContent = "";
        for (let n = 1; n <= configs(); n++) {
            const button = document.createElement("button");
            button.type = "button";
            button.className = "keymap-config" + (n === page.config ? " is-on" : "");
            button.setAttribute("role", "radio");
            button.setAttribute("aria-checked", String(n === page.config));
            button.setAttribute("aria-label", `Config ${n}`);
            button.tabIndex = n === page.config ? 0 : -1;
            button.disabled = page.busy;
            button.textContent = String(n);
            button.title = canWrite() ? `Switch the keyboard to Config ${n}` : `Show Config ${n}`;
            button.onclick = () => pickConfig(n);
            button.onkeydown = (event) => {
                const step = {ArrowRight: 1, ArrowLeft: -1}[event.key];
                if (!step) return;
                event.preventDefault();
                box.children[(n - 1 + step + configs()) % configs()]?.focus();
            };
            box.appendChild(button);
        }
    }

    function drawLegend() {
        const box = $("keymap-legend");
        box.textContent = "";
        for (const [klass, text] of view().legend) {
            const item = document.createElement("span");
            const swatch = document.createElement("i");
            swatch.className = klass;
            item.append(swatch, text);
            box.appendChild(item);
        }
    }

    function drawBoard() {
        const hint = $("keymap-hint");
        if (!page.info?.supported) hint.textContent = "Apex Pro 2024 only";
        else if (page.loading) hint.textContent = page.loading;
        else if (page.read) hint.textContent = view().hint();
        else hint.textContent = "";
        $("keymap-read").disabled = page.busy || !page.info?.supported;
        const reset = $("keymap-reset");
        const actuationView = page.view === "actuation";
        const rapidView = page.view === "rapid";
        reset.hidden = !canWrite() || !(page.view === "base" || actuationView || rapidView);
        reset.disabled = page.busy || !page.read
            || (rapidView ? rapidKeys() : actuationView ? deepKeys() : remappedKeys()).length === 0;
        reset.title = rapidView
            ? "Rapid Trigger off on every key, GG's default"
            : actuationView
                ? `Every key fires at ${tenthsText(ACTUATION_DEFAULT)} again, GG's default`
                : "Every key sends itself again, as from the factory";

        const box = $("board");
        box.textContent = "";
        box.classList.toggle("is-loading", !!page.loading);
        if (!state.board) return;
        const grid = document.createElement("div");
        grid.className = "keyboard-grid";
        const rows = state.board.rows;
        const width = Math.max(...rows.map((row) => row.keys.reduce((x, key) => x + key.gap + key.w, 0)));
        const height = Math.max(...rows.flatMap((row) => row.keys.map((key) => row.y + key.h)));
        grid.style.aspectRatio = `${width} / ${height}`;
        grid.setAttribute("role", "group");
        grid.setAttribute("aria-label", "Keyboard keys");
        for (const row of rows) {
            let x = 0;
            for (const key of row.keys) {
                x += key.gap;
                const label = key.label || nameOf(key.hid);
                if (page.view !== "base") {
                    grid.appendChild(featureKey(key, label, x, width, row.y, height));
                    x += key.w;
                    continue;
                }
                const binding = page.read?.keys.get(key.hid);
                const sends = sendsOf(key.hid);
                const button = document.createElement("button");
                button.type = "button";
                button.style.left = `${x / width * 100}%`;
                button.style.top = `${row.y / height * 100}%`;
                button.style.width = `calc(${key.w / width * 100}% - 2px)`;
                button.style.height = `calc(${key.h / height * 100}% - 2px)`;
                Object.assign(button.dataset, {x, y: row.y, w: key.w, h: key.h});
                let klass = "board-key";
                const cap = document.createElement("span");
                cap.textContent = label;
                button.appendChild(cap);
                const remapped = sends !== null && sends !== key.hid;
                if (remapped) {
                    klass += page.pending.has(key.hid) ? " is-pending" : " is-custom";
                    const below = document.createElement("small");
                    below.textContent = nameOf(sends);
                    button.appendChild(below);
                }
                if (page.selected === key.hid) klass += " is-on";
                if (page.read && !binding) klass += " is-absent";
                else if (page.read && !binding.editable) klass += " is-locked";
                const usable = !!binding?.editable && !page.busy;
                button.className = klass;
                button.disabled = !usable;
                button.setAttribute("aria-pressed", String(page.selected === key.hid));
                button.setAttribute("aria-label", remapped ? `${label}, sends ${nameOf(sends)}` : label);
                if (page.read && binding && !binding.editable) button.title = "This key does something other than a plain key: it is left as it is.";
                if (usable) button.onclick = () => selectKey(key.hid);
                grid.appendChild(button);
                x += key.w;
            }
        }
        box.appendChild(grid);
        grid.dataset.units = String(width);
        observeBoard(grid);
        placeKeys(grid);
    }

    /* Whole-pixel key positions: with percentages, each edge was rounded on its own and the 2 px gaps came out
       uneven (between 5 and 6, for one). Both edges of a key are rounded from the same grid, so neighbours always
       sit 2 px apart. Runs again when the board is resized. */
    function placeKeys(grid) {
        const unit = grid.clientWidth / Number(grid.dataset.units);
        if (!unit) return;
        for (const key of grid.querySelectorAll(".board-key")) {
            const x = Number(key.dataset.x), y = Number(key.dataset.y);
            const left = Math.round(x * unit), top = Math.round(y * unit);
            const right = Math.round((x + Number(key.dataset.w)) * unit);
            const bottom = Math.round((y + Number(key.dataset.h)) * unit);
            key.style.left = `${left}px`;
            key.style.top = `${top}px`;
            key.style.width = `${right - left - 2}px`;
            key.style.height = `${bottom - top - 2}px`;
        }
    }

    /* Watch only the board on screen; created on first use (a function, so it is there before any draw). */
    function observeBoard(grid) {
        if (typeof ResizeObserver === "undefined") return;
        observeBoard.watcher ??= new ResizeObserver((entries) => {
            for (const entry of entries) placeKeys(entry.target);
        });
        observeBoard.watcher.disconnect();
        observeBoard.watcher.observe(grid);
    }

    /* A key of the board on a read-only tab: what that tab says about it. */
    function featureKey(key, label, x, width, y, height) {
        const button = document.createElement("button");
        button.type = "button";
        button.style.left = `${x / width * 100}%`;
        button.style.top = `${y / height * 100}%`;
        button.style.width = `calc(${key.w / width * 100}% - 2px)`;
        button.style.height = `calc(${key.h / height * 100}% - 2px)`;
        Object.assign(button.dataset, {x, y, w: key.w, h: key.h});
        const cap = document.createElement("span");
        cap.textContent = label;
        button.appendChild(cap);
        const shown = page.read ? view().key(key.hid) : null;
        let klass = "board-key";
        if (page.read && !shown) klass += " is-locked";
        if (shown) {
            klass += shown.klass;
            if (shown.small) {
                const below = document.createElement("small");
                below.textContent = shown.small;
                button.appendChild(below);
            }
        }
        if (page.selected === key.hid && shown) klass += " is-on";
        button.className = klass;
        const usable = !!shown && !page.busy;
        button.disabled = !usable;
        button.setAttribute("aria-pressed", String(page.selected === key.hid));
        button.setAttribute("aria-label", shown?.small ? `${label}, ${shown.small}` : label);
        if (usable) button.onclick = () => selectKey(key.hid);
        return button;
    }

    function drawKey() {
        const details = $("keymap-details");
        $("keymap-actuation-edit").hidden = true;
        $("keymap-rapid-edit").hidden = true;
        $("keymap-dual-advanced").hidden = true;
        if (page.view === "rapid" && page.read && canWrite() && (page.selected === null || rapidEditable(page.selected))) {
            $("keymap-edit").hidden = true;
            details.hidden = true;
            return drawRapidKey(page.selected);
        }
        if (page.view === "actuation" && page.read && page.selected !== null && actuationEditable(page.selected)) {
            $("keymap-edit").hidden = true;
            details.hidden = true;
            return drawActuationKey(page.selected);
        }
        if (page.view === "meta" && page.read && page.selected !== null && metaEditable(page.selected)) {
            details.hidden = true;
            return drawMetaKey(page.selected);
        }
        if (page.view === "dual" && page.read && page.selected !== null && dualEditable(page.selected)) {
            details.hidden = true;
            return drawDualKey(page.selected);
        }
        if (page.view !== "base") {
            $("keymap-edit").hidden = true;
            const hid = page.selected;
            const known = page.read && hid !== null && view().key(hid);
            details.hidden = !known;
            $("keymap-key-empty").hidden = false;
            $("keymap-key-empty").textContent = !page.read
                ? (page.info?.supported ? "The keys appear once the config is read." : "Connect an Apex Pro 2024 to see its keys.")
                : known
                    ? (canWrite() && view().note) || "Read-only for now: changing this needs a GG capture to verify the bytes first."
                    : "Pick a key to see its setting.";
            $("keymap-key-hint").textContent = known ? capOf(hid) : page.read ? "Click a key on the board" : "";
            details.textContent = "";
            if (!known) return;
            for (const [term, value] of view().details(hid)) {
                const row = document.createElement("div");
                const dt = document.createElement("dt");
                dt.textContent = term;
                const dd = document.createElement("dd");
                dd.textContent = value;
                row.append(dt, dd);
                details.appendChild(row);
            }
            return;
        }
        details.hidden = true;
        const hid = page.selected;
        const editing = hid !== null && !!page.read && !!page.read.keys.get(hid)?.editable;
        $("keymap-edit").hidden = !editing;
        $("keymap-key-empty").hidden = editing;
        if (!editing) {
            $("keymap-key-hint").textContent = page.read ? "Click a key on the board" : "";
            $("keymap-key-empty").textContent = page.read
                ? "Pick a key to choose what it sends."
                : page.info?.supported ? "The keys appear once the config is read." : "Connect an Apex Pro 2024 to remap its keys.";
            return;
        }
        $("keymap-key-hint").textContent = capOf(hid);
        $("keymap-key").textContent = `${capOf(hid)} sends`;
        const sends = sendsOf(hid);
        const target = $("keymap-target");
        target.textContent = "";
        const name = document.createElement("span");
        name.textContent = longName(sends) + (sends === hid ? " (itself)" : "");
        const chevron = document.createElement("span");
        chevron.className = "keymap-target-chevron";
        chevron.setAttribute("aria-hidden", "true");
        chevron.textContent = "▾";
        target.append(name, chevron);
        target.disabled = page.busy;
        target.title = "Choose the key it sends";
        // Undo drops the change not written yet; Reset key makes the key send itself, as from the factory.
        const undo = $("keymap-undo");
        undo.hidden = !page.pending.has(hid);
        undo.disabled = page.busy;
        undo.title = `Back to ${longName(originalOf(hid))}, as the config holds it`;
        const reset = $("keymap-default");
        reset.textContent = "Reset key";
        // When the config already has the key sending itself, Undo is the same thing.
        reset.hidden = sends === hid || originalOf(hid) === hid;
        reset.disabled = page.busy;
        reset.title = `${capOf(hid)} sends ${longName(hid)} again, as from the factory`;
    }

    /* The Key panel on the META tab: what the key does with META held. */
    function drawMetaKey(hid) {
        $("keymap-edit").hidden = false;
        $("keymap-key-empty").hidden = true;
        $("keymap-key-hint").textContent = capOf(hid);
        $("keymap-key").textContent = `META + ${capOf(hid)} sends`;
        const action = metaOf(hid);
        const target = $("keymap-target");
        target.textContent = "";
        const name = document.createElement("span");
        name.textContent = actionName(action);
        const chevron = document.createElement("span");
        chevron.className = "keymap-target-chevron";
        chevron.setAttribute("aria-hidden", "true");
        chevron.textContent = "▾";
        target.append(name, chevron);
        target.disabled = page.busy;
        target.title = "Choose what META + this key sends";
        const undo = $("keymap-undo");
        undo.hidden = !page.pendingMeta.has(hid);
        undo.disabled = page.busy;
        undo.title = `Back to ${actionName(metaHeld(hid))}, as the config holds it`;
        const reset = $("keymap-default");
        reset.hidden = action.kind === "clear" || metaHeld(hid).kind === "clear" && page.pendingMeta.has(hid);
        reset.disabled = page.busy;
        reset.textContent = "Remove";
        reset.title = `META + ${capOf(hid)} does nothing`;
    }

    /* ----- The key picker: the keys a key can send, in groups, with a search ----- */

    /* Fuller names than the board's caps, where the cap is terse. */
    const LONG_NAMES = {
        Bksp: "Backspace", Caps: "Caps Lock", Esc: "Escape", PrtSc: "Print Screen", ScrLk: "Scroll Lock",
        Ins: "Insert", Del: "Delete", PgUp: "Page Up", PgDn: "Page Down", NumLk: "Num Lock", Menu: "Menu",
        NONUS: "ISO # key", LCtrl: "Left Ctrl", LShft: "Left Shift", LAlt: "Left Alt", LWin: "Left Win",
        RCtrl: "Right Ctrl", RShft: "Right Shift", RAlt: "Right Alt", RWin: "Right Win",
        Left: "Left arrow", Right: "Right arrow", Up: "Up arrow", Down: "Down arrow", "Ke Ent": "Num Enter",
    };
    const longName = (hid) => {
        const name = nameOf(hid);
        if (LONG_NAMES[name]) return LONG_NAMES[name];
        return name.startsWith("Ke ") ? "Num " + name.slice(3) : name;
    };

    const inRange = (from, to) => (hid) => hid >= from && hid <= to;
    const PICKER_GROUPS = [
        ["Letters", inRange(0x04, 0x1D)],
        ["Numbers", inRange(0x1E, 0x27)],
        ["Function", inRange(0x3A, 0x45)],
        ["Modifiers", inRange(0xE0, 0xE7)],
        ["Editing", (hid) => [0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x39, 0x65].includes(hid)],
        ["Navigation", inRange(0x46, 0x52)],
        ["Symbols", inRange(0x2D, 0x38)],
        ["Numpad", inRange(0x53, 0x64)],
    ];
    const groupOf = (hid) => PICKER_GROUPS.find(([, has]) => has(hid))?.[0] || "Other";
    const picker = {group: "All", query: ""};

    function openPicker() {
        const hid = page.selected;
        if (hid === null || page.busy) return;
        picker.query = "";
        picker.group = "All";
        $("keymap-picker-key").textContent = page.view === "meta" ? `META + ${capOf(hid)} SENDS`
            : page.view === "dual" ? `PRESSED DEEPER, ${capOf(hid)} ALSO SENDS` : `${capOf(hid)} SENDS`;
        $("keymap-picker-search").value = "";
        drawPicker();
        $("keymap-picker").showModal();
        $("keymap-picker-search").focus();
    }

    /* Everything the picker offers: keys, and on the META tab media keys and "nothing". */
    function pickerItems(hid) {
        const meta = page.view === "meta" || page.view === "dual";
        const items = [];
        if (meta) {
            items.push({group: "Media", name: "Nothing", long: page.view === "dual" ? "Nothing more pressed deeper" : "No META action", value: {kind: "clear"}});
            for (const media of page.info.media || []) {
                items.push({group: "Media", name: media.name, long: media.name, value: {kind: "media", code: media.code}});
            }
        }
        for (const target of page.info.targets) {
            items.push({
                group: groupOf(target.hid),
                name: target.name,
                long: longName(target.hid),
                self: target.hid === hid,
                value: meta ? {kind: "key", code: target.hid} : target.hid,
            });
        }
        return items;
    }

    function drawPicker() {
        const hid = page.selected;
        const meta = page.view === "meta" || page.view === "dual";
        const current = page.view === "dual" ? dualOf(hid) : meta ? metaOf(hid) : sendsOf(hid);
        const isCurrent = (item) => meta ? sameAction(item.value, current) : item.value === current;
        const groupNames = [...(meta ? ["Media"] : []), ...PICKER_GROUPS.map(([group]) => group)];
        const nav = $("keymap-picker-groups");
        nav.textContent = "";
        for (const name of ["All", ...groupNames]) {
            const chip = document.createElement("button");
            chip.type = "button";
            chip.className = "keymap-chip" + (name === picker.group ? " is-on" : "");
            chip.setAttribute("aria-pressed", String(name === picker.group));
            chip.textContent = name;
            chip.onclick = () => {
                picker.group = name;
                drawPicker();
            };
            nav.appendChild(chip);
        }
        nav.hidden = !!picker.query;

        const query = picker.query.trim().toLowerCase();
        const matches = (item) => !query
            || item.name.toLowerCase().includes(query)
            || item.long.toLowerCase().includes(query);
        const list = $("keymap-picker-list");
        list.textContent = "";
        const groups = new Map();
        for (const item of pickerItems(hid)) {
            const group = item.group;
            if (!query && picker.group !== "All" && group !== picker.group) continue;
            if (!matches(item)) continue;
            if (!groups.has(group)) groups.set(group, []);
            groups.get(group).push(item);
        }
        const order = [...groupNames, "Other"];
        for (const group of order.filter((name) => groups.has(name))) {
            const section = document.createElement("section");
            const heading = document.createElement("h3");
            heading.textContent = group;
            const grid = document.createElement("div");
            grid.className = "keymap-picker-grid";
            for (const item of groups.get(group)) {
                const button = document.createElement("button");
                button.type = "button";
                let klass = "keymap-pick";
                if (isCurrent(item)) klass += " is-on";
                if (item.self && !meta) klass += " is-self";
                if (group === "Media") klass += " is-wide";
                button.className = klass;
                button.textContent = item.name;
                button.title = item.long + (item.self && !meta ? " (the key itself)" : "");
                button.setAttribute("aria-label", button.title);
                button.setAttribute("aria-pressed", String(isCurrent(item)));
                button.onclick = () => {
                    if (page.view === "dual") { setDual(hid, {action: item.value}); draw(); }
                    else if (meta) setMeta(hid, item.value);
                    else setTarget(hid, item.value);
                    $("keymap-picker").close();
                    $("keymap-target").focus();
                };
                grid.appendChild(button);
            }
            section.append(heading, grid);
            list.appendChild(section);
        }
        if (!groups.size) {
            const none = document.createElement("p");
            none.className = "keymap-note";
            none.textContent = `No key matches "${picker.query}".`;
            list.appendChild(none);
        }
    }

    function drawChanges() {
        const list = $("keymap-changes");
        list.textContent = "";
        const changes = changeCount();
        $("keymap-count").textContent = changes ? `${changes} not written` : "none";
        const addChange = (text, select, title, drop) => {
            const item = document.createElement("li");
            const label = document.createElement("span");
            label.textContent = text;
            label.onclick = select;
            const remove = document.createElement("button");
            remove.type = "button";
            remove.className = "keymap-remove";
            remove.textContent = "×";
            remove.title = title;
            remove.setAttribute("aria-label", title);
            remove.disabled = page.busy;
            remove.onclick = drop;
            item.append(label, remove);
            list.appendChild(item);
        };
        for (const [from, action] of page.pendingMeta) {
            addChange(
                `META + ${capOf(from)}  →  ${actionName(action)}`,
                () => { pickView("meta"); selectKey(from); },
                `Keep META + ${capOf(from)} as it is`,
                () => setMeta(from, metaHeld(from)),
            );
        }
        const secondByDistance = new Map();
        for (const [hid, change] of page.pendingDual) {
            if ("action" in change || hasAction(hid)) {
                addChange(
                    `Deeper ${capOf(hid)}  \u2192  ${dualText(hid)}`,
                    () => { pickView("dual"); selectKey(hid); },
                    `Keep the dual binding of ${capOf(hid)} as it is`,
                    () => { page.pendingDual.delete(hid); draw(); },
                );
            } else {
                const key = change.tenths ?? 0;
                if (!secondByDistance.has(key)) secondByDistance.set(key, []);
                secondByDistance.get(key).push(hid);
            }
        }
        for (const [tenths, hids] of secondByDistance) {
            const who = hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ");
            addChange(
                `Second point of ${who}  \u2192  ${tenths ? tenthsText(tenths) : "off"}`,
                () => { pickView("dual"); selectKey(hids[0]); },
                `Keep the second point of ${who} as it is`,
                () => { for (const hid of hids) page.pendingDual.delete(hid); draw(); },
            );
        }
        // Rapid Trigger changes: one line for the keys turned on, one for those turned off.
        for (const on of [true, false]) {
            const hids = [...page.pendingRelease].filter(([, value]) => value === on).map(([hid]) => hid);
            if (!hids.length) continue;
            const who = hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ");
            addChange(
                `Rapid Trigger ${on ? "on" : "off"}: ${who}`,
                () => { pickView("rapid"); selectKey(hids[0]); },
                `Keep Rapid Trigger of ${who} as it is`,
                () => { for (const hid of hids) page.pendingRelease.delete(hid); draw(); },
            );
        }
        // Actuation changes: one line per distance, so "every key at 1.0 mm" stays one line.
        const byDistance = new Map();
        for (const [hid, tenths] of page.pendingActuation) {
            if (!byDistance.has(tenths)) byDistance.set(tenths, []);
            byDistance.get(tenths).push(hid);
        }
        for (const [tenths, hids] of byDistance) {
            const who = hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ");
            addChange(
                `Actuation of ${who}  \u2192  ${tenthsText(tenths)}`,
                () => { pickView("actuation"); selectKey(hids[0]); },
                `Keep the actuation point of ${who} as it is`,
                () => { for (const hid of hids) page.pendingActuation.delete(hid); draw(); },
            );
        }
        for (const [from, to] of page.pending) {
            const item = document.createElement("li");
            const text = document.createElement("span");
            text.textContent = `${capOf(from)}  →  ${nameOf(to)}`;
            text.onclick = () => { pickView("base"); selectKey(from); };
            const remove = document.createElement("button");
            remove.type = "button";
            remove.className = "keymap-remove";
            remove.textContent = "×";
            remove.title = `Keep ${capOf(from)} as it is`;
            remove.setAttribute("aria-label", remove.title);
            remove.disabled = page.busy;
            remove.onclick = () => setTarget(from, originalOf(from));
            item.append(text, remove);
            list.appendChild(item);
        }
        list.hidden = changes === 0;

        const write = $("keymap-write");
        write.textContent = `Write to Config ${page.config}`;
        write.hidden = changes === 0;
        write.disabled = page.busy || !canWrite();
        $("keymap-discard").hidden = changes === 0;
        $("keymap-discard").disabled = page.busy;
        $("keymap-status").textContent = statusText(changes);
    }

    /* The line of the Changes panel: what happened last, or what to do next. */
    function statusText(changes) {
        if (page.loading) return "";
        if (page.failed) return page.failed;
        if (changes && !canWrite()) return "Writing is available on the Apex Pro Gen 3 (2024) only.";
        if (changes) return "Nothing reaches the keyboard until you write.";
        if (page.note) return page.note;
        const layout = page.read?.layout;
        if (layout && layout.name !== "ANSI") {
            return `The keyboard is set to ${layout.name} in GG, and this page draws ANSI. If yours is ANSI, set GG's Keyboard Layout to English (US).`;
        }
        if (page.read) return "Click keys on the board to change them.";
        return "";
    }

    function draw() {
        drawTabs();
        drawLegend();
        drawBoard();
        drawKey();
        drawChanges();
    }

    /* ----- Actions ----- */

    const byHid = (list) => new Map((list || []).map((entry) => [entry.hid, entry]));
    const keysOf = (answer) => ({
        config: answer.config,
        sha256: answer.sha256,
        keys: byHid(answer.keys),
        meta: byHid(answer.features?.meta),
        dual: byHid(answer.features?.dual_binding),
        actuation: byHid(answer.features?.actuation?.keys),
        actuationInfo: answer.features?.actuation || {},
        dualActuation: byHid(answer.features?.dual_actuation),
        // What the keyboard says it is (GG's Keyboard Layout setting); null when it did not say.
        layout: answer.layout ?? null,
    });

    /* Run one request to the keyboard, with the page locked and `loading` shown meanwhile. */
    async function withKeyboard(loading, work) {
        page.loading = loading;
        page.failed = null;
        page.busy = true;
        draw();
        const wait = $("keymap-wait");
        $("keymap-wait-message").textContent = loading;
        if (!wait.open) wait.showModal();
        try {
            await work();
        } catch (reason) {
            page.failed = String(reason);
            say(reason);
        } finally {
            page.loading = "";
            page.busy = false;
            wait.close();
            draw();
        }
    }

    async function confirmDrop() {
        if (!changeCount()) return true;
        return Confirm.ask({
            title: "Unwritten changes",
            message: `${plural(changeCount(), "change is", "changes are")} not written yet. Drop them?`,
            confirm: "Drop changes",
            cancel: "Keep them",
        });
    }

    function setConfig(n) {
        page.config = n;
        localStorage.setItem(configKey(), String(n));
    }

    function forget() {
        page.read = null;
        page.pending.clear();
        page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        page.selected = null;
        page.note = "";
    }

    /* A tab: switch the keyboard to that config (or, in a build that only reads, show it). */
    async function pickConfig(n) {
        if (page.busy || n === page.config) return;
        if (!(await confirmDrop())) return;
        if (!canWrite()) {
            setConfig(n);
            forget();
            return read();
        }
        const previous = page.config;
        await withKeyboard(`Switching to Config ${n}…`, async () => {
            try {
                const answer = await invoke("keymap_switch", {config: n});
                setConfig(n);
                forget();
                page.read = keysOf(answer);
                say(`Config ${n} active`);
            } catch (reason) {
                setConfig(previous);
                throw `The keyboard stays on Config ${previous}: ${reason}`;
            }
        });
        $("keymap-configs").querySelector('[aria-checked="true"]')?.focus();
    }

    function selectKey(hid) {
        page.selected = hid;
        draw();
        if (page.view === "base" || page.view === "meta" && metaEditable(hid) || page.view === "dual" && dualEditable(hid)) {
            $("keymap-target").focus();
        }
        else if (page.view === "actuation" && actuationEditable(hid)) $("keymap-actuation").focus();
        else if (page.view === "rapid" && rapidEditable(hid)) $("keymap-rt").focus();
    }

    function pickView(name, focus = false) {
        if (!VIEWS[name] || name === page.view) return;
        page.view = name;
        localStorage.setItem("keymap-view", name);
        draw();
        if (focus) $("keymap-views").querySelector('[aria-selected="true"]')?.focus();
    }

    function setTarget(hid, to) {
        if (to === originalOf(hid)) page.pending.delete(hid);
        else page.pending.set(hid, to);
        page.note = "";
        draw();
    }

    async function read() {
        if (page.busy || !page.info?.supported) return;
        const config = page.config;
        await withKeyboard("Reading from the keyboard…", async () => {
            page.read = null;
            page.read = keysOf(await invoke("keymap_read", {config}));
            page.pending.clear();
            page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        });
    }

    /* Every plain key sends itself again: the factory binding. Written at once, after one confirmation. */
    async function resetToDefault() {
        if (page.view === "actuation") return resetActuation();
        if (page.view === "rapid") return resetRapid();
        if (page.busy || !page.read || !canWrite()) return;
        const keys = remappedKeys();
        if (!keys.length) return;
        page.pending.clear();
        page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        for (const hid of keys) {
            if (originalOf(hid) !== hid) page.pending.set(hid, hid);
        }
        page.selected = null;
        draw();
        if (!page.pending.size) return;
        const locked = [...page.read.keys.values()].filter((b) => !b.editable).length;
        await write({
            title: "Reset the key bindings",
            message: `${plural(page.pending.size, "key goes", "keys go")} back to sending itself, as from the factory.`
                + (locked ? ` ${plural(locked, "key that is not a plain key is", "keys that are not plain keys are")} left as it is.` : ""),
            confirm: "Reset and write",
        });
    }

    /* Every key fires at GG's default point again. Written at once, after one confirmation. */
    async function resetActuation() {
        if (page.busy || !page.read || !canWrite()) return;
        const keys = deepKeys();
        if (!keys.length) return;
        page.pending.clear();
        page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        for (const hid of keys) setActuation(hid, ACTUATION_DEFAULT);
        page.selected = null;
        draw();
        if (!page.pendingActuation.size) return;
        await write({
            title: "Reset the actuation point",
            message: `${plural(page.pendingActuation.size, "key fires", "keys fire")} at ${tenthsText(ACTUATION_DEFAULT)} again, GG's default.`,
            confirm: "Reset and write",
        });
    }

    /* Rapid Trigger off on every key, GG's default. Written at once, after one confirmation. */
    async function resetRapid() {
        if (page.busy || !page.read || !canWrite()) return;
        const keys = rapidKeys();
        if (!keys.length) return;
        page.pending.clear();
        page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        for (const hid of keys) setRapid(hid, false);
        page.selected = null;
        draw();
        if (!page.pendingRelease.size) return;
        await write({
            title: "Turn Rapid Trigger off",
            message: `Rapid Trigger goes off on ${plural(page.pendingRelease.size, "key", "keys")}, GG's default.`,
            confirm: "Turn off and write",
        });
    }

    async function write(ask = {}) {
        if (page.busy || !page.read || !changeCount() || !canWrite()) return;
        const config = page.config;
        const remaps = [...page.pending].map(([from, to]) => ({from, to}));
        const meta = [...page.pendingMeta].map(([from, action]) => ({from, action}));
        const actuation = [...page.pendingActuation].map(([hid, tenths]) => ({hid, tenths_mm: tenths}));
        const release = [...page.pendingRelease].map(([hid, on]) => ({hid, rapid_trigger: on}));
        const dual = [...page.pendingDual].map(([hid, change]) => ({
            hid,
            ...("action" in change ? {action: change.action} : {}),
            ...("tenths" in change ? {tenths_mm: change.tenths ?? 0} : {}),
        }));
        // Actuation changes read as one line per distance, as in the Changes panel.
        const byDistance = new Map();
        for (const a of actuation) byDistance.set(a.tenths_mm, [...(byDistance.get(a.tenths_mm) || []), a.hid]);
        const items = [
            ...remaps.map((r) => `${capOf(r.from)} → ${nameOf(r.to)}`),
            ...meta.map((m) => `META + ${capOf(m.from)} → ${actionName(m.action)}`),
            ...dual.filter((d) => "action" in d || hasAction(d.hid)).map((d) => `Pressed deeper, ${capOf(d.hid)} → ${dualText(d.hid)}`),
            ...(() => {
                const points = dual.filter((d) => !("action" in d) && !hasAction(d.hid));
                const groups = new Map();
                for (const d of points) groups.set(d.tenths_mm, [...(groups.get(d.tenths_mm) || []), d.hid]);
                return [...groups].map(([tenths, hids]) => `Second point of ${hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ")} → ${tenths ? tenthsText(tenths) : "off"}`);
            })(),
            ...[true, false].flatMap((on) => {
                const hids = release.filter((r) => r.rapid_trigger === on).map((r) => r.hid);
                return hids.length ? [`Rapid Trigger ${on ? "on" : "off"}: ${hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ")}`] : [];
            }),
            ...[...byDistance].map(([tenths, hids]) => `${hids.length > 3 ? plural(hids.length, "key", "keys") : hids.map(capOf).join(", ")} fire${hids.length === 1 ? "s" : ""} at ${tenthsText(tenths)}`),
        ];
        const ok = await Confirm.ask({
            eyebrow: `CONFIG ${config}`,
            title: ask.title || "Write to the keyboard",
            message: ask.message || `Write ${plural(items.length, "change", "changes")} to Config ${config}?`,
            items,
            note: `For a few seconds the keyboard uses another config, then Config ${config} again once the write is checked. Do not unplug it meanwhile.`,
            confirm: ask.confirm || "Write",
        });
        if (!ok) return;
        await withKeyboard(`Writing Config ${config}…`, async () => {
            const answer = await invoke("keymap_write", {config, expected: page.read.sha256, remaps, meta, actuation, dual, release});
            page.pending.clear();
            page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
            if (answer.verified) {
                page.read = keysOf({...answer, config});
                page.note = `Written and checked. Config ${config} is active with the new keys.`;
                say(`Config ${config} written`);
            } else {
                // The keyboard stayed on the config it ran during the write.
                setConfig(answer.running);
                page.read = null;
                throw `Config ${config} did not read back as written, so the keyboard stays on Config ${answer.running}. Do not use Config ${config}; details are in ${answer.journal}`;
            }
        });
        if (!page.read && !page.busy && !page.failed) await read();
    }

    const viewTabs = [...$("keymap-views").querySelectorAll("[data-view]")];
    for (const [index, tab] of viewTabs.entries()) {
        tab.onclick = () => pickView(tab.dataset.view);
        tab.onkeydown = (event) => {
            const step = {ArrowRight: 1, ArrowLeft: -1}[event.key];
            if (!step) return;
            event.preventDefault();
            pickView(viewTabs[(index + step + viewTabs.length) % viewTabs.length].dataset.view, true);
        };
    }

    // The keyboard cannot be interrupted mid-transfer: Escape does not close the wait.
    $("keymap-wait").addEventListener("cancel", (event) => event.preventDefault());

    $("keymap-read").onclick = async () => {
        if (await confirmDrop()) await read();
    };
    $("keymap-write").onclick = () => write();
    $("keymap-reset").onclick = resetToDefault;
    $("keymap-discard").onclick = () => {
        page.pending.clear();
        page.pendingMeta.clear();
        page.pendingActuation.clear();
        page.pendingDual.clear();
        page.pendingRelease.clear();
        draw();
    };
    $("keymap-target").onclick = openPicker;
    $("keymap-undo").onclick = () => {
        if (page.view === "dual") {
            page.pendingDual.delete(page.selected);
            draw();
        } else if (page.view === "meta") setMeta(page.selected, metaHeld(page.selected));
        else setTarget(page.selected, originalOf(page.selected));
    };
    // Base tab: the key sends itself again. META tab: META + the key does nothing.
    $("keymap-default").onclick = () => page.view === "dual"
        ? (setDual(page.selected, {action: {kind: "clear"}, tenths: null}), draw())
        : page.view === "meta"
            ? setMeta(page.selected, {kind: "clear"})
            : setTarget(page.selected, page.selected);
    $("keymap-dual-point").oninput = () => {
        $("keymap-dual-point-value").textContent = tenthsText(Number($("keymap-dual-point").value));
    };
    $("keymap-dual-point").onchange = () => {
        setDual(page.selected, {tenths: Number($("keymap-dual-point").value)});
        draw();
        $("keymap-dual-point").focus();
    };
    // The folded second point stays as the user left it while they move between keys.
    $("keymap-dual-advanced").addEventListener("toggle", () => {
        if (!$("keymap-dual-advanced-summary").hidden) $("keymap-dual-advanced").dataset.touched = "1";
    });
    $("keymap-dual-point-off").onclick = () => {
        setDual(page.selected, {tenths: null});
        draw();
    };
    // GG's own "every key" for the second point (canary_2024::BoardLayout::in_all_second); as in GG (`2.pcapng`), a
    // key with a second action moves with the rest. Off leaves those keys alone: their action needs the point.
    $("keymap-dual-point-all").onclick = () => {
        const tenths = dualPointOf(page.selected);
        for (const [hid, entry] of page.read.dualActuation) {
            if (!entry.in_all || tenths == null && hasAction(hid)) continue;
            setDual(hid, {tenths});
        }
        draw();
    };
    $("keymap-actuation").oninput = () => {
        $("keymap-actuation-value").textContent = tenthsText(Number($("keymap-actuation").value));
    };
    $("keymap-actuation").onchange = () => {
        setActuation(page.selected, Number($("keymap-actuation").value));
        draw();
        $("keymap-actuation").focus();
    };
    $("keymap-rt").onchange = () => {
        setRapid(page.selected, $("keymap-rt").checked);
        draw();
        $("keymap-rt").focus();
    };
    // GG's own "every key" for Rapid Trigger: the second point's, LWin included (`RT.pcapng`).
    const rapidAll = (on) => {
        for (const [hid, entry] of page.read.actuation) if (entry.release_in_all) setRapid(hid, on);
        draw();
    };
    $("keymap-rt-all-on").onclick = () => rapidAll(true);
    $("keymap-rt-all-off").onclick = () => rapidAll(false);
    $("keymap-actuation-undo").onclick = () => {
        page.pendingActuation.delete(page.selected);
        draw();
    };
    $("keymap-actuation-default").onclick = () => {
        setActuation(page.selected, ACTUATION_DEFAULT);
        draw();
    };
    $("keymap-actuation-all").onclick = () => {
        const tenths = actuationOf(page.selected);
        if (tenths == null) return;
        // GG's own "every key": the keys it sets at once (see canary_2024::ACTUATION_NOT_IN_ALL).
        for (const [hid, entry] of page.read.actuation) if (entry.in_all) setActuation(hid, tenths);
        draw();
    };
    $("keymap-picker-close").onclick = () => $("keymap-picker").close();
    $("keymap-picker-search").oninput = () => {
        picker.query = $("keymap-picker-search").value;
        drawPicker();
    };
    // Enter takes the first key that matches the search.
    $("keymap-picker-search").onkeydown = (event) => {
        if (event.key !== "Enter") return;
        event.preventDefault();
        $("keymap-picker-list").querySelector(".keymap-pick")?.click();
    };
    // A click on the dimmed window around the picker closes it.
    $("keymap-picker").addEventListener("click", (event) => {
        const box = $("keymap-picker").getBoundingClientRect();
        const outside = event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom;
        if (event.target === $("keymap-picker") && outside) $("keymap-picker").close();
    });

    // Each keyboard keeps the config it showed last, apart from every other keyboard.
    const configKey = () => `keymap-config:${state.keyboardPid ?? "none"}`;

    window.Keymap = {
        async start() {
            page.config = Number(localStorage.getItem(configKey()) || localStorage.getItem("keymap-config")) || 1;
            try {
                page.info = await invoke("keymap_info");
            } catch (reason) {
                page.info = null;
            }
            draw();
        },
        /* Another keyboard was picked: forget what was read from the last one. */
        reset() {
            page.read = null;
            page.failed = null;
            page.note = "";
            page.selected = null;
            page.pending.clear();
            page.pendingMeta.clear();
            page.pendingActuation.clear();
            page.pendingDual.clear();
            page.pendingRelease.clear();
        },
        show() {
            draw();
            // The config is read when the page is first opened; Reload reads it again.
            if (!page.read && !page.busy && !page.failed) void read();
        },
    };
})();
