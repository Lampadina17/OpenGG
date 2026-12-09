/* The page of the window.
 *
 * It asks the program for the state and draws it: the lighting of the
 * keyboard and the bindings of its keys.  Every control applies itself: there
 * is no button to press.
 */

const invoke = window.__TAURI__.core.invoke;
const appWindow = window.__TAURI__.window.getCurrentWindow();

WindowControls.attach(document, appWindow);
const EFFECTS = ["static", "breathing", "spectrum", "wave", "wavereverse", "wavecenter", "gradient", "off"];
const EFFECT_LABELS = {wavereverse: "Reverse wave", wavecenter: "Center wave"};

/* The mark of every effect: a little drawing, in the tile of the effect. */
const EFFECT_MARKS = {
    static: '<circle cx="8" cy="8" r="4.2"/>',
    breathing: '<circle cx="8" cy="8" r="3.4"/><circle cx="8" cy="8" r="6.4" opacity="0.45"/>',
    spectrum: '<path d="M2 11h12"/><path d="M2 8.5h12" opacity="0.65"/><path d="M2 6h12" opacity="0.35"/>',
    wave: '<path d="M1.5 8c1.6-3.4 3.2-3.4 4.8 0s3.2 3.4 4.8 0 3.2-3.4 4.9 0"/>',
    wavereverse: '<path d="M1.5 8c1.6 3.4 3.2 3.4 4.8 0s3.2-3.4 4.8 0 3.2 3.4 4.9 0"/>',
    wavecenter: '<path d="M2 8h12M5 5l-3 3 3 3M11 5l3 3-3 3"/>',
    gradient: '<rect x="2" y="4.5" width="12" height="7" rx="2"/><path d="M2 9h12" opacity="0.45"/>',
    off: '<circle cx="8" cy="8" r="5.4"/><path d="M4.4 4.4l7.2 7.2"/>',
};

const state = {
    page: "devices",
    keyboardPid: null,
    devices: [],
    keyboard: null,
    zones: 1,
    lighting: null,
    board: null,
    oled: null,
    oledDrawing: false,
    perKeyEditor: false,
    fullSupport: false,
    unsafeMode: false,
};

const $ = (id) => document.getElementById(id);

const hex = (rgb) => "#" + rgb.map((v) => v.toString(16).padStart(2, "0")).join("");

/* Whether two colours are the same, whatever the case they are written in. */
const sameColour = (one, other) => one.toUpperCase() === other.toUpperCase();

const rgbOf = (value) => [
    parseInt(value.slice(1, 3), 16),
    parseInt(value.slice(3, 5), 16),
    parseInt(value.slice(5, 7), 16),
];

/* The lighting. */

function drawEffects() {
    const box = $("effects");
    box.textContent = "";
    $("gradient-note").hidden = !state.keyboard || state.zones > 1;
    for (const effect of EFFECTS) {
        const pill = document.createElement("button");
        pill.className = "pill" + (state.lighting.effect === effect ? " is-on" : "");
        if (effect === "gradient" && state.keyboard && state.zones <= 1) {
            pill.dataset.blocked = "true";
            pill.title = "Per-key gradients are not yet supported by OpenGG for this device";
        }
        const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        icon.setAttribute("class", "pill-icon");
        icon.setAttribute("viewBox", "0 0 16 16");
        icon.innerHTML = EFFECT_MARKS[effect] || "";
        pill.appendChild(icon);
        pill.appendChild(document.createTextNode(EFFECT_LABELS[effect] || effect[0].toUpperCase() + effect.slice(1)));
        pill.onclick = () => {
            if (pill.disabled) return;
            state.lighting.effect = effect;
            drawEffects();
            applyLighting();
        };
        box.appendChild(pill);
    }
}

function drawLighting() {
    const lighting = state.lighting;
    // The popup shows the colour the keyboard has, unless the user is writing
    // one in the field: the editor keeps its own colour until it is applied.
    if (!$("key-editor").open) {
        setEditorColor(hex(lighting.color), lighting.follow_accent);
        setEditorSecondColor(hex(lighting.second));
    }
    $("speed").value = lighting.speed;
    $("brightness").value = lighting.brightness;
    $("speed-value").textContent = lighting.speed.toFixed(2) + " Hz";
    $("brightness-value").textContent = lighting.brightness + "%";
    $("external").checked = lighting.external;
    $("editor-accent").hidden = !lighting.accent_supported;
    $("editor-second-wrap").hidden = !["wave", "wavereverse", "wavecenter", "gradient"].includes(lighting.effect);
    $("speed-control").hidden = !["breathing", "spectrum", "wave", "wavereverse", "wavecenter"].includes(lighting.effect);
    // The switch keeps working: it is the way back from the lights of another program.
    document.querySelectorAll("#page-rgb input").forEach((input) => {
        input.disabled = lighting.external && input.id !== "external";
    });
    // The effects and the settings are greyed out as a whole: they do not work
    // while another program holds the lights.
    document.querySelectorAll("#page-rgb .pill").forEach((pill) => {
        pill.disabled = lighting.external || lighting.follow_accent || pill.dataset.blocked === "true";
    });
    $("page-rgb").classList.toggle("is-external", lighting.external);
    // The preview opens the lighting editor: it is greyed out with the rest
    // while another program holds the lights.
    $("preview").disabled = lighting.external || !state.keyboard;
    $("rgb-lead").textContent = state.keyboard ? "on " + state.keyboard : "no keyboard";
}

let lightingRequestRunning = false;
let pendingLighting = null;

async function applyLighting() {
    const lighting = state.lighting;
    lighting.speed = parseFloat($("speed").value);
    lighting.brightness = parseInt($("brightness").value, 10);
    pendingLighting = {
        effect: lighting.effect,
        color: lighting.color,
        second: lighting.second,
        speed: lighting.speed,
        brightness: lighting.brightness,
    };
    drawLighting();
    if (lightingRequestRunning) return;
    lightingRequestRunning = true;
    while (pendingLighting) {
        const request = pendingLighting;
        pendingLighting = null;
        try {
            const result = await invoke("set_lighting", request);
            if (!pendingLighting) state.lighting = result;
        } catch (reason) {
            say(reason);
        }
    }
    lightingRequestRunning = false;
    drawLighting();
}

/* The preview: the keyboard, painted with the effect. */

let previewSvg = null;

function buildPreview() {
    const box = $("preview");
    box.textContent = "";
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "-0.2 -0.2 24.4 6.7");
    svg.setAttribute("preserveAspectRatio", "xMidYMid meet");
    for (const row of state.board.rows) {
        let x = 0;
        for (const key of row.keys) {
            x += key.gap;
            const rect = document.createElementNS("http://www.w3.org/2000/svg", "rect");
            rect.setAttribute("x", x.toFixed(3));
            rect.setAttribute("y", row.y.toFixed(3));
            rect.setAttribute("width", (key.w - 0.06).toFixed(3));
            rect.setAttribute("height", (key.h - 0.06).toFixed(3));
            rect.setAttribute("rx", "0.12");
            rect.dataset.row = String(state.board.rows.indexOf(row));
            // [EXPERIMENTAL] On the Apex Pro (2024), the position represented
            // as Menu in the generic layout is the SteelSeries/Fn key (0xF0).
            const steelSeriesKey = state.perKeyEditor && key.hid === 0x65;
            rect.dataset.hid = String(steelSeriesKey ? 0xf0 : key.hid);
            rect.dataset.label = steelSeriesKey ? "SS" : (key.label || String(key.hid));
            svg.appendChild(rect);
            x += key.w;
        }
    }
    box.appendChild(svg);
    previewSvg = svg;
}

async function paintPreview() {
    if (!previewSvg) return;
    let colors = [];
    try {
        colors = await invoke("preview");
    } catch (reason) {
        return;
    }
    const rects = previewSvg.querySelectorAll("rect");
    rects.forEach((rect) => {
        const x = Number(rect.getAttribute("x")) + Number(rect.getAttribute("width")) / 2;
        const zone = Math.min(colors.length - 1, Math.max(0, Math.floor(x / 24 * colors.length)));
        const color = colors.length ? colors[zone] : [255, 255, 255];
        const base = appliedKeyColors?.get(Number(rect.dataset.hid));
        const shown = base ? previewKeyColor(base, x / 24) : color;
        rect.setAttribute("fill", `rgba(${shown[0]}, ${shown[1]}, ${shown[2]}, 0.92)`);
    });
}

let appliedKeyColors = null;
let previewStarted = performance.now();
let previewEffect = null;
let editorChanges = new Map();

function previewKeyColor(hexColor, x) {
    const lighting = state.lighting;
    if (previewEffect !== lighting.effect) {
        previewEffect = lighting.effect;
        previewStarted = performance.now();
    }
    const phase = (performance.now() - previewStarted) / 1000 * lighting.speed;
    const color = rgbOf(hexColor);
    let factor = lighting.brightness / 100;
    if (lighting.effect === "off") factor = 0;
    if (lighting.effect === "breathing") factor *= (Math.sin(phase * 2 * Math.PI) + 1) / 2;
    if (["wave", "wavereverse", "wavecenter"].includes(lighting.effect)) {
        const position = lighting.effect === "wavereverse" ? 1 - x : lighting.effect === "wavecenter" ? Math.abs(x - 0.5) * 2 : x;
        factor *= (Math.sin((phase - position) * 2 * Math.PI) + 1) / 2;
    }
    if (lighting.effect === "spectrum") {
        const hue = (phase * 6) % 6;
        const component = (offset) => Math.max(0, Math.min(1, Math.abs((hue + offset) % 6 - 3) - 1));
        color[0] *= component(0);
        color[1] *= component(4);
        color[2] *= component(2);
    }
    return color.map((channel) => Math.round(channel * factor));
}
const EDITOR_COLORS = ["#FFFFFF", "#B8C8FF", "#647CFF", "#713CFF", "#C841E6", "#FF5995", "#F14C4C", "#FF8A3D", "#F7D14A", "#8DD75A", "#33BCA2", "#35BDE5", "#475569", "#000000"];

/* The colours of the editor are local until they are applied: the keyboard
   keeps the ones the program holds. */
let editorColor = "#FFFFFF";
let editorSecondColor = "#0000FF";
let editorFollowAccent = false;

function setEditorColor(value, followAccent = false) {
    if (!/^#[0-9a-f]{6}$/i.test(value)) return false;
    editorFollowAccent = !!followAccent;
    editorColor = value.toUpperCase();
    $("editor-color").value = editorColor;
    $("editor-color").removeAttribute("aria-invalid");
    $("editor-color-preview").style.backgroundColor = editorColor;
    $("editor-palette").querySelectorAll("button").forEach((button) => {
        button.setAttribute("aria-pressed", String(button.id === "editor-accent"
            ? editorFollowAccent : !editorFollowAccent && button.dataset.color === editorColor));
    });
    updateEditorCount();
    return true;
}

function setEditorSecondColor(value) {
    if (!/^#[0-9a-f]{6}$/i.test(value)) return false;
    editorSecondColor = value.toUpperCase();
    $("editor-second-color").value = editorSecondColor;
    $("editor-second-color").removeAttribute("aria-invalid");
    $("editor-second-preview").style.backgroundColor = editorSecondColor;
    updateEditorCount();
    return true;
}

for (const color of EDITOR_COLORS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "editor-swatch";
    button.dataset.color = color;
    button.style.backgroundColor = color;
    button.setAttribute("aria-label", `Choose ${color}`);
    button.addEventListener("click", () => setEditorColor(color));
    $("editor-palette").appendChild(button);
}

// The accent the keyboard can follow: Windows' own, or the desktop's on Linux.
const ACCENT_NAME = navigator.userAgent.includes("Windows") ? "Windows accent" : "system accent";
$("editor-accent").setAttribute("aria-label", `Follow the ${ACCENT_NAME} colour`);
$("editor-accent").title = `Follow the ${ACCENT_NAME} colour on the whole keyboard`;
$("editor-accent").lastChild.textContent = ACCENT_NAME[0].toUpperCase() + ACCENT_NAME.slice(1);

$("editor-accent").addEventListener("click", async () => {
    try {
        const color = await invoke("system_accent");
        if (!color) throw new Error(`The ${ACCENT_NAME} colour is unavailable.`);
        setEditorColor(hex(color), true);
        $("editor-error").hidden = true;
    } catch (reason) {
        $("editor-error").textContent = String(reason);
        $("editor-error").hidden = false;
    }
});

function updateEditorCount() {
    const keys = editorChanges.size;
    const modeChanged = editorFollowAccent !== !!state.lighting.follow_accent;
    const colour = modeChanged || (!editorFollowAccent &&
        (!sameColour(editorColor, hex(state.lighting.color)) || !sameColour(editorSecondColor, hex(state.lighting.second))));
    const parts = [];
    if (keys && !editorFollowAccent) parts.push(`${keys} ${keys === 1 ? "key" : "keys"}`);
    if (colour) parts.push("colour");
    $("editor-perkey").hidden = !state.perKeyEditor || editorFollowAccent;
    $("editor-second-color").disabled = editorFollowAccent;
    $("editor-color-help").textContent = editorFollowAccent
        ? `Follows the ${ACCENT_NAME} on the whole keyboard. Choose a normal colour to stop following.`
        : "Choose a preset or enter a hex colour, for example #FF8800.";
    $("editor-count").textContent = parts.length ? `${parts.join(" and ")} changed` : "No changes";
    $("editor-apply").disabled = parts.length === 0;
    $("editor-reset").disabled = parts.length === 0;
}

function paintEditorKey(rect, color) {
    rect.setAttribute("fill", color);
    editorChanges.set(Number(rect.dataset.hid), color);
    updateEditorCount();
}
function openKeyEditor() {
    if (state.lighting.external) {
        say("Disable external lighting control before editing the lights.");
        return;
    }
    editorChanges = new Map();
    $("editor-error").hidden = true;
    setEditorColor(hex(state.lighting.color), state.lighting.follow_accent);
    setEditorSecondColor(hex(state.lighting.second));
    updateEditorCount();
    const board = $("editor-board");
    board.textContent = "";
    if (!state.perKeyEditor) {
        $("key-editor").showModal();
        return;
    }
    const svg = previewSvg.cloneNode(true);
    svg.querySelectorAll("rect").forEach((rect) => {
        rect.setAttribute("fill", appliedKeyColors?.get(Number(rect.dataset.hid)) || hex(state.lighting.color));
        rect.dataset.originalFill = rect.getAttribute("fill") || "#ffffff";
        rect.setAttribute("tabindex", "0");
        rect.setAttribute("role", "button");
        rect.setAttribute("aria-label", `Paint ${rect.dataset.label}`);
        const paint = () => paintEditorKey(rect, editorColor);
        rect.addEventListener("click", paint);
        rect.addEventListener("keydown", (event) => {
            if (event.key === "Enter" || event.key === " ") { event.preventDefault(); paint(); }
        });
        const label = document.createElementNS("http://www.w3.org/2000/svg", "text");
        label.setAttribute("x", Number(rect.getAttribute("x")) + Number(rect.getAttribute("width")) / 2);
        label.setAttribute("y", Number(rect.getAttribute("y")) + Number(rect.getAttribute("height")) / 2);
        label.textContent = rect.dataset.label;
        const availableWidth = Math.max(0.3, Number(rect.getAttribute("width")) - 0.18);
        if (label.textContent.length * 0.16 > availableWidth) {
            label.setAttribute("textLength", availableWidth);
            label.setAttribute("lengthAdjust", "spacingAndGlyphs");
        }
        svg.appendChild(label);
    });
    board.appendChild(svg);
    $("key-editor").showModal();
}

$("preview").addEventListener("click", openKeyEditor);
$("editor-close").addEventListener("click", () => $("key-editor").close());
$("editor-cancel").addEventListener("click", () => $("key-editor").close());
$("editor-color").addEventListener("input", (event) => {
    const input = event.currentTarget;
    if (!setEditorColor(input.value)) input.setAttribute("aria-invalid", "true");
});
$("editor-color").addEventListener("blur", () => setEditorColor(editorColor, editorFollowAccent));
$("editor-second-color").addEventListener("input", (event) => {
    const input = event.currentTarget;
    if (!setEditorSecondColor(input.value)) input.setAttribute("aria-invalid", "true");
});
$("editor-second-color").addEventListener("blur", () => setEditorSecondColor(editorSecondColor));
$("editor-fill").addEventListener("click", () => {
    $("editor-board").querySelectorAll("rect").forEach((rect) => paintEditorKey(rect, editorColor));
});
$("editor-reset").addEventListener("click", () => {
    $("editor-board").querySelectorAll("rect").forEach((rect) => rect.setAttribute("fill", rect.dataset.originalFill));
    editorChanges.clear();
    setEditorColor(hex(state.lighting.color), state.lighting.follow_accent);
    setEditorSecondColor(hex(state.lighting.second));
    updateEditorCount();
});
$("editor-apply").addEventListener("click", async () => {
    const modeChanged = editorFollowAccent !== !!state.lighting.follow_accent;
    const colourChanged = modeChanged || (!editorFollowAccent &&
        (!sameColour(editorColor, hex(state.lighting.color)) || !sameColour(editorSecondColor, hex(state.lighting.second))));
    const keysChanged = !editorFollowAccent && editorChanges.size > 0;
    if (!colourChanged && !keysChanged) {
        $("editor-error").textContent = "There is nothing to apply.";
        $("editor-error").hidden = false;
        return;
    }
    const changes = new Map(editorChanges);
    const palette = new Map(appliedKeyColors || []);
    for (const rect of $("editor-board").querySelectorAll("rect")) {
        const hid = Number(rect.dataset.hid);
        if (!palette.has(hid)) palette.set(hid, hex(state.lighting.color));
    }
    for (const [hid, color] of changes) palette.set(hid, color);
    const colors = [...$("editor-board").querySelectorAll("rect")].map((rect) => {
        const hid = Number(rect.dataset.hid);
        const x = Math.max(0, Math.min(1, (Number(rect.getAttribute("x")) + Number(rect.getAttribute("width")) / 2) / 24));
        return [hid, rgbOf(palette.get(hid)), x];
    });
    $("editor-apply").disabled = true;
    $("editor-fill").disabled = true;
    $("editor-reset").disabled = true;
    $("editor-cancel").disabled = true;
    $("editor-close").disabled = true;
    $("editor-board").inert = true;
    try {
        if (editorFollowAccent) {
            state.lighting = await invoke("set_follow_accent", {enabled: true});
            appliedKeyColors = null;
        } else if (state.lighting.follow_accent) {
            state.lighting = await invoke("set_follow_accent", {enabled: false});
        }
        if (colourChanged && !editorFollowAccent) {
            state.lighting = await invoke("set_lighting", {
                effect: state.lighting.effect,
                color: rgbOf(editorColor),
                second: rgbOf(editorSecondColor),
                speed: state.lighting.speed,
                brightness: state.lighting.brightness,
            });
        }
        if (keysChanged) {
            await invoke("set_per_key_lighting", {colors});
            appliedKeyColors = palette;
            $("editor-board").querySelectorAll("rect").forEach((rect) => {
                if (changes.has(Number(rect.dataset.hid))) rect.dataset.originalFill = rect.getAttribute("fill");
            });
        }
        editorChanges.clear();
        $("editor-error").hidden = true;
        say(editorFollowAccent ? `The keyboard follows the ${ACCENT_NAME} colour.`
            : keysChanged ? "The colours are applied to the keyboard." : "The colour is applied to the keyboard.");
    } catch (reason) {
        $("editor-error").textContent = String(reason);
        $("editor-error").hidden = false;
    }
    finally {
        $("editor-fill").disabled = false;
        $("editor-cancel").disabled = false;
        $("editor-close").disabled = false;
        $("editor-board").inert = false;
        drawEffects();
        drawLighting();
        updateEditorCount();
    }
});

/* The on-board OLED. */

/* The file last loaded, as grey levels: Dithering and Contrast turn it into pixels again. Drawing on it, Clear
   and Reset let go of it. Both settings are kept by the window. */
let oledSource = null;
/* While Contrast is dragged, the editor shows the slider's picture, not the animation. */
let oledAdjusting = false;
const oledConvert = {
    dither: localStorage.getItem("oled-dither") !== "off",
    // The slider's range; a value kept from a wider one is brought into it.
    contrast: Math.max(-20, Math.min(100, Number(localStorage.getItem("oled-contrast")) || 0)),
};
function convertOled() {
    const pixels = oledSource.grey.map((grey) => OledImage.convert(grey, oledConvert));
    return oledSource.inverted ? pixels.map((frame) => frame.map((on) => !on)) : pixels;
}
async function writeOledSource() {
    const pixels = convertOled();
    if (pixels.length > 1) await writeOledAnimation(pixels);
    else await writeOled(pixels[0]);
}

/* An animation plays in the editor as it plays on the keyboard: the editor shows the frame the daemon last wrote
   (oled_display_snapshot), so both move together. Without a keyboard taking the frames, the editor plays the
   animation on its own clock. The pencil draws on still pictures only. */
let oledAnimation = null;
function playOled() {
    if (oledAnimation || !state.oled?.frames) return;
    const run = {start: Date.now()};
    oledAnimation = run;
    const tick = async () => {
        if (oledAnimation !== run) return;
        const frames = state.oled?.frames;
        if (!frames) return stopOled();
        let pixels = null;
        if (!oledAdjusting && !$("oled-view-profile").hidden && document.visibilityState === "visible") {
            try {
                const frame = await invoke("oled_display_snapshot");
                if (frame && Date.now() - frame.written_at_ms <= 1000) pixels = bytesToPixels(frame.bytes);
            } catch (reason) {
                pixels = null;
            }
            if (oledAnimation !== run || !state.oled?.frames) return;
            if (!pixels) pixels = frames[Math.floor((Date.now() - run.start) / OledImage.STEP_MS) % frames.length];
            paintOled(pixels);
        }
        run.timer = setTimeout(tick, OledImage.STEP_MS / 2);
    };
    void tick();
}
function stopOled() {
    if (oledAnimation) clearTimeout(oledAnimation.timer);
    oledAnimation = null;
}
/* A written frame: 640 bytes, row by row, the first pixel in the high bit. */
function bytesToPixels(bytes) {
    if (!Array.isArray(bytes) || bytes.length !== 640) return null;
    const pixels = new Array(128 * 40);
    for (let index = 0; index < pixels.length; index++) pixels[index] = (bytes[index >> 3] & (0x80 >> (index & 7))) !== 0;
    return pixels;
}

function drawOled(pixels = state.oled?.frames?.[0] ?? state.oled?.pixels) {
    const canvas = $("oled");
    const empty = $("oled-empty");
    if (empty) empty.hidden = !!state.oled;
    const unavailable = !state.oled;
    const animated = !!state.oled?.frames;
    for (const id of ["oled-load", "oled-clear", "oled-invert", "oled-reset"]) $(id).disabled = unavailable || state.oledDrawing;
    for (const id of ["oled-dither", "oled-contrast"]) $(id).disabled = unavailable || state.oledDrawing || !oledSource;
    canvas.inert = unavailable || animated;
    canvas.title = animated ? "An animation: Clear or Reset to draw again." : "Drag to draw. Right-drag to erase.";
    $("oled-hint").textContent = animated
        ? `128 × 40 · animation, ${state.oled.frames.length} frames`
        : "128 × 40";
    if (animated) playOled();
    else stopOled();
    paintOled(pixels);
}

function paintOled(pixels) {
    const canvas = $("oled");
    const painter = canvas.getContext("2d");
    painter.fillStyle = "#0c0c0c";
    painter.fillRect(0, 0, canvas.width, canvas.height);
    if (!state.oled || !pixels) return;
    painter.fillStyle = "#f0f0f0";
    pixels.forEach((on, index) => {
        if (!on) return;
        const x = index % state.oled.width;
        const y = Math.floor(index / state.oled.width);
        painter.fillRect(x, y, 1, 1);
    });
}

async function loadOled() {
    const answer = await invoke("oled");
    state.oled = {...answer, frames: answer.frames?.map(OledImage.unpack) ?? null};
    drawOled();
}

/* Play an animation on the keyboard: its frames, one every 100 ms, as GG does. */
async function writeOledAnimation(frames) {
    if (!state.oled) return;
    for (const id of ["oled-load", "oled-clear", "oled-invert", "oled-reset", "oled-dither", "oled-contrast"]) $(id).disabled = true;
    $("oled").inert = true;
    document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: true}));
    try {
        await invoke("set_oled_animation", {frames: frames.map(OledImage.pack)});
        state.oled.frames = frames;
        state.oled.pixels = frames[0];
    } catch (reason) {
        say(reason);
        // The keyboard may have taken it anyway: show what OpenGG kept.
        await loadOled().catch(() => {});
    } finally {
        drawOled();
        document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: false}));
    }
}

async function writeOled(pixels) {
    if (!state.oled) return;
    for (const id of ["oled-load", "oled-clear", "oled-invert", "oled-reset", "oled-dither", "oled-contrast"]) $(id).disabled = true;
    $("oled").inert = true;
    document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: true}));
    try {
        await invoke("set_oled", {pixels});
        state.oled.pixels = pixels;
        state.oled.frames = null;
        drawOled();
    } catch (reason) {
        say(reason);
    } finally {
        drawOled();
        document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: false}));
    }
}

document.addEventListener("oledviewchange", () => {
    oledPencil.cancel();
    if (!$("oled-view-profile").hidden) void loadOled().catch(say);
});

/* The pages. */

/* Back goes up one level: the mouse's back button, Alt+Left or the keyboard's Back key. An open popup (the
   lighting editor, the key picker, a confirmation) is closed as Escape would; a page of the device goes to the
   Devices page; the Devices page is the top. */
function navigate(page) {
    if (page !== state.page) showPage(page);
}

function goUp() {
    const popups = document.querySelectorAll("dialog[open]");
    const popup = popups[popups.length - 1];
    if (popup) {
        // The popup's own Escape handling runs first (a confirmation answers Cancel), then it closes.
        const cancel = new Event("cancel", {cancelable: true});
        if (popup.dispatchEvent(cancel) && popup.open) popup.close();
        return;
    }
    if (state.page !== "devices") showPage("devices");
}

// The side buttons: 3 is back. Both side buttons are swallowed so the web view does not act on them.
window.addEventListener("mousedown", (event) => {
    if (event.button === 3 || event.button === 4) event.preventDefault();
});
window.addEventListener("mouseup", (event) => {
    if (event.button !== 3 && event.button !== 4) return;
    event.preventDefault();
    if (event.button === 3) goUp();
});
window.addEventListener("keydown", (event) => {
    if (event.key !== "BrowserBack" && !(event.altKey && event.key === "ArrowLeft")) return;
    event.preventDefault();
    goUp();
});

function showPage(page) {
    oledPencil.cancel();
    state.page = page;
    // The home (Devices) has no navigation bar: the pages belong to the device picked on it.
    document.body.dataset.page = page;
    const headings = {
        devices: "Devices",
        rgb: "Lighting",
        keybind: "Keyboard",
        oled: "OLED",
        settings: "Settings",
    };
    $("page-title").textContent = headings[page];
    document.querySelector(".content").scrollTop = 0;
    document.querySelectorAll(".tab").forEach((tab) => {
        const on = tab.dataset.page === page;
        tab.classList.toggle("is-on", on);
        tab.setAttribute("aria-selected", on ? "true" : "false");
    });
    document.querySelectorAll(".page").forEach((element) => {
        element.classList.toggle("is-on", element.id === "page-" + page);
    });
    // A keyboard off the whitelist: the lighting only. Its tabs are greyed out; the banner says why.
    $("untested-banner").hidden = !(state.keyboard && !state.fullSupport) || state.page === "devices";
    if (page === "keybind") window.Keymap?.show();
    if (page === "oled") {
        loadOled();
    }
    if (page === "settings") void loadSettings();
}

function say(text, detail = "") {
    $("status").textContent = text;
    $("status").title = String(detail);
}

/* The devices: one card per connected SteelSeries device. A model with a picture in devices/ shows it; any
   other is drawn by type. */

const DEVICE_PICTURES = {
    0x1640: "devices/apex-pro-gen3.png",     // Apex Pro Gen 3
    0x1642: "devices/apex-pro-tkl-gen3.png", // Apex Pro TKL Gen 3
    0x1644: "devices/apex-pro-tkl-gen3.png", // Apex Pro TKL Wireless Gen 3, receiver
    0x1646: "devices/apex-pro-tkl-gen3.png", // Apex Pro TKL Wireless Gen 3, cable
};

const DEVICE_ART = {
    Keyboard: `<svg viewBox="0 0 160 80" aria-hidden="true"><rect x="4" y="14" width="152" height="56" rx="7"/>
        <path d="M18 28h10M34 28h10M50 28h10M66 28h10M82 28h10M98 28h10M114 28h10M130 28h12M18 40h14M38 40h10M54 40h10
        M70 40h10M86 40h10M102 40h10M118 40h24M18 52h18M42 52h10M58 52h10M74 52h10M90 52h10M106 52h36M44 62h72"/></svg>`,
    Headset: `<svg viewBox="0 0 120 110" aria-hidden="true"><path d="M22 66V54a38 38 0 0 1 76 0v12"/>
        <rect x="12" y="62" width="22" height="36" rx="7"/><rect x="86" y="62" width="22" height="36" rx="7"/>
        <path d="M34 90c8 10 20 12 30 12"/><circle cx="68" cy="102" r="3"/></svg>`,
    Mouse: `<svg viewBox="0 0 90 130" aria-hidden="true"><rect x="10" y="6" width="70" height="118" rx="35"/>
        <path d="M45 6v40M10 46h70"/><rect x="41" y="18" width="8" height="16" rx="4"/></svg>`,
    Unknown: `<svg viewBox="0 0 110 110" aria-hidden="true"><rect x="10" y="10" width="90" height="90" rx="12"/>
        <path d="M42 44a13 13 0 1 1 18 12c-4 2-5 5-5 9M55 78v2"/></svg>`,
};

const SUPPORT_TEXT = {
    full: "Full support",
    unsafe: "Unsafe: untested",
    lighting: "Lighting only",
    none: "Not supported",
};

function drawDevices() {
    const grid = $("device-grid");
    grid.replaceChildren();
    $("device-empty").hidden = state.devices.length > 0;
    for (const device of state.devices) {
        const support = device.support || "none";
        const usable = device.type === "Keyboard" && support !== "none";
        const card = document.createElement("button");
        card.type = "button";
        card.className = "device-card";
        card.disabled = !usable;
        card.classList.toggle("is-current", usable && device.pid === state.keyboardPid);
        card.title = usable ? `Set up ${device.name}` : `${device.name}: not tested end to end, so OpenGG leaves it alone`;

        const status = document.createElement("span");
        status.className = `device-status is-${support}`;
        status.textContent = SUPPORT_TEXT[support] || SUPPORT_TEXT.none;

        const art = document.createElement("span");
        art.className = "device-art";
        const picture = DEVICE_PICTURES[device.pid];
        if (picture) {
            const image = document.createElement("img");
            image.src = picture;
            image.alt = "";
            image.draggable = false;
            // A picture that cannot be loaded gives way to the drawing.
            image.onerror = () => { art.innerHTML = DEVICE_ART[device.type] || DEVICE_ART.Unknown; };
            art.appendChild(image);
        } else {
            art.innerHTML = DEVICE_ART[device.type] || DEVICE_ART.Unknown;
        }

        const foot = document.createElement("span");
        foot.className = "device-foot";
        const name = document.createElement("strong");
        name.textContent = device.name;
        const kind = document.createElement("span");
        kind.className = "device-type";
        kind.textContent = device.type;
        foot.append(name, kind);

        card.append(status, art, foot);
        if (usable) card.onclick = () => selectKeyboard(device.pid);
        grid.appendChild(card);
    }
}

async function selectKeyboard(pid) {
    if (pid !== state.keyboardPid) {
        try {
            const page = await invoke("select_keyboard", {productId: pid});
            window.Keymap?.reset();
            applyPageState(page);
        } catch (reason) {
            say("The keyboard could not be opened", reason);
            return;
        }
    }
    navigate("rgb");
}

/* What the open keyboard may do, feature by feature: Keybind on the tested keyboard only; OLED on the tested
   keyboard, and on another keyboard with a screen in unsafe mode. Lighting is always on. The banner says why. */
function drawSupport() {
    const off = !!state.keyboard && !state.fullSupport;
    document.querySelectorAll(".tab[data-tested-only]").forEach((tab) => {
        tab.disabled = off;
        tab.title = off ? "Not tested on this keyboard: lighting only" : "";
    });
    document.querySelectorAll(".tab[data-feature=\"oled\"]").forEach((tab) => {
        const oledOff = !!state.keyboard && !state.oledAllowed;
        tab.disabled = oledOff;
        tab.title = oledOff ? "No screen OpenGG can drive on this keyboard, or unsafe mode is off" : "";
    });
    $("untested-banner").hidden = !off || state.page === "devices";
    $("untested-model").textContent = state.keyboard || "this keyboard";
    $("untested-title").textContent = state.unsafeMode ? "Unsafe mode on this keyboard" : "Lighting only on this keyboard";
    $("untested-safe").hidden = state.unsafeMode;
    $("untested-unsafe").hidden = !state.unsafeMode;
    $("unsafe-mode").checked = state.unsafeMode;
    $("unsafe-mode-row").classList.toggle("is-on", state.unsafeMode);
    $("unsafe-mode-note").textContent = state.unsafeMode ? "Untested allowed" : "Tested only";
    $("who").textContent = state.keyboard || "no keyboard";
}

/* The start. */

function applyPageState(page) {
    state.keyboard = page.keyboard;
    state.keyboardPid = page.keyboard_pid ?? null;
    state.devices = page.devices || [];
    state.zones = page.zones;
    state.perKeyEditor = page.per_key_editor;
    state.fullSupport = page.full_support;
    // Not `state.oled`: that is the OLED editor's picture.
    state.oledAllowed = !!page.oled;
    state.unsafeMode = !!page.unsafe_mode;
    drawSupport();
    $("preview").disabled = !state.keyboard;
    $("preview").title = state.perKeyEditor
        ? "Click the keyboard to open the lighting editor and paint the keys"
        : "Click the keyboard to open the lighting editor";
    state.lighting = page.lighting;
    state.board = page.board;
    $("who").textContent = page.keyboard || "no keyboard";
    $("zones-hint").textContent = page.zones + (page.zones === 1 ? " zone" : " zones");
    drawEffects();
    drawLighting();
    buildPreview();
    drawDevices();
    window.Keymap?.start();
}

/* Devices plugged in or out. The page looks again every few seconds and on Refresh: the Devices page shows only
   what is connected, and when the open keyboard goes, the window lets go of it and comes back here. */
let refreshing = null;
function refreshDevices({manual = false} = {}) {
    if (refreshing) return refreshing;
    if (manual) {
        $("device-refresh").disabled = true;
        $("device-refresh").classList.add("is-spinning");
    }
    refreshing = (async () => {
        try {
            const answer = await invoke("refresh_devices");
            const before = JSON.stringify(state.devices);
            state.devices = answer.devices || [];
            if (answer.lost) {
                // Its popups (lighting editor, confirmations) go with it.
                document.querySelectorAll("dialog[open]").forEach((dialog) => dialog.close());
                window.Keymap?.reset();
                applyPageState(await invoke("page_state"));
                showPage("devices");
                say(`${answer.lost} was disconnected.`);
            } else if (JSON.stringify(state.devices) !== before) {
                drawDevices();
            }
            if (manual) {
                const count = state.devices.length;
                say(count ? `${count} ${count === 1 ? "device" : "devices"} connected.` : "No SteelSeries device is connected.");
            }
        } catch (reason) {
            if (manual) say("The devices could not be listed", reason);
        } finally {
            refreshing = null;
            $("device-refresh").disabled = false;
            $("device-refresh").classList.remove("is-spinning");
        }
    })();
    return refreshing;
}
$("device-refresh").onclick = () => refreshDevices({manual: true});

async function init() {
    applyPageState(await invoke("page_state"));
    showPage("devices");
    setInterval(paintPreview, 60);
    setInterval(() => {
        if (document.visibilityState === "visible") void refreshDevices();
    }, 3000);
}

/* Unsafe mode: asked once when it is turned on, never when it is turned off. */
$("unsafe-mode").onchange = async () => {
    const on = $("unsafe-mode").checked;
    if (on) {
        const ok = await window.Confirm.ask({
            eyebrow: "UNSAFE MODE",
            title: "Use untested support?",
            warning: "Partly implemented features, possibly never tested, including writes to a device's memory. Turn it on only if you know what you are doing.",
            confirm: "Turn on",
        });
        if (!ok) {
            $("unsafe-mode").checked = false;
            return;
        }
    }
    try {
        applyPageState(await invoke("set_unsafe_mode", {on}));
        say(on ? "Unsafe mode is on" : "Unsafe mode is off");
    } catch (reason) {
        $("unsafe-mode").checked = !on;
        say("Unsafe mode could not be changed", reason);
    }
};

// The logo and the device chip of the sidebar both go back to the Devices page.
$("who").onclick = () => navigate("devices");
$("brand").onclick = () => navigate("devices");

document.querySelectorAll(".tab").forEach((tab) => {
    tab.onclick = () => navigate(tab.dataset.page);
});

const theme = Theme.start({window, document, invoke});

/* Settings: the app's own preferences, not a device's. */

function showSettingsError(reason) {
    $("settings-error").textContent = reason ? String(reason) : "";
    $("settings-error").hidden = !reason;
}

function drawSettings(settings) {
    drawThemeChoice();
    $("settings-window-accent").checked = theme.windowAccent();
    $("settings-version").textContent = settings.version;
    $("settings-config").textContent = settings.config_path || "unknown";
    $("settings-port").value = settings.gamesense_port;
    $("settings-poll").value = settings.poll_interval_secs;

    // Startup: Linux writes the login entry; on Windows it is `opengg autostart enable`.
    $("settings-startup").hidden = settings.autostart === null;
    $("settings-autostart").checked = !!settings.autostart;
    $("settings-autostart-note").textContent = settings.autostart_stale
        ? `It starts another copy of OpenGG (${settings.autostart_command}): turn it off and on to start this one.`
        : "The window starts hidden, in the tray.";

    // The service: Linux only.
    const service = settings.service;
    $("settings-service").hidden = !service;
    if (service) {
        let label;
        let text;
        let ok = false;
        if (!service.installed) {
            label = "Not installed";
            text = settings.linked
                ? "No service is installed: the daemon runs inside this window and stops with it. Install the .deb package for one that keeps running."
                : "No service is installed and no daemon runs: the window paints the keyboard itself.";
        } else if (service.ready) {
            label = "Running";
            ok = true;
            text = service.enabled
                ? "It drives the lighting and the OLED, keeps your choices and paints them again at login and when the keyboard comes back."
                : "It runs now but does not start at login: Restart enables it.";
        } else if (service.active) {
            label = "Outdated";
            text = "It runs an older OpenGG that does not take the window's lighting: Restart runs the installed one.";
        } else {
            label = "Stopped";
            text = "It is not running: Restart starts it and enables it at login.";
        }
        $("settings-service").dataset.state = ok ? "ok" : "warn";
        $("settings-service-state").textContent = label;
        $("settings-service-text").textContent = text;
        $("settings-service-restart").hidden = !service.installed;
    }
}

async function loadSettings() {
    try {
        drawSettings(await invoke("settings_state"));
        showSettingsError(null);
    } catch (reason) {
        showSettingsError(reason);
    }
}

async function settingsAction(button, call, done) {
    button.disabled = true;
    try {
        drawSettings(await call());
        showSettingsError(null);
        if (done) say(done);
    } catch (reason) {
        showSettingsError(reason);
        await loadSettings();
    } finally {
        button.disabled = false;
    }
}

$("open-settings").onclick = () => navigate(state.page === "settings" ? "devices" : "settings");
// The theme slider: three positions, the thumb under the one chosen.
function drawThemeChoice() {
    const choice = theme.theme();
    $("settings-theme").dataset.value = choice;
    document.querySelectorAll('input[name="settings-theme"]').forEach((input) => {
        input.checked = input.value === choice;
    });
}
document.querySelectorAll('input[name="settings-theme"]').forEach((input) => {
    input.onchange = () => {
        theme.setTheme(input.value);
        drawThemeChoice();
    };
});
drawThemeChoice();
$("settings-window-accent").onchange = () => theme.setWindowAccent($("settings-window-accent").checked);
$("settings-autostart").onchange = () => {
    const on = $("settings-autostart").checked;
    return settingsAction($("settings-autostart"), () => invoke("set_autostart", {on}),
        on ? "OpenGG starts at login" : "OpenGG no longer starts at login");
};
$("settings-service-restart").onclick = () => {
    $("settings-service-state").textContent = "Restarting…";
    return settingsAction($("settings-service-restart"), () => invoke("restart_service"), "The OpenGG service restarted");
};
$("settings-daemon-save").onclick = () => settingsAction($("settings-daemon-save"), () => invoke("set_daemon_settings", {
    gamesensePort: parseInt($("settings-port").value, 10),
    pollIntervalSecs: parseInt($("settings-poll").value, 10),
}), "Saved: restart the service to apply");

$("speed").oninput = applyLighting;
$("brightness").oninput = applyLighting;

window.__TAURI__.event.listen("accent-lighting-changed", ({payload}) => {
    if (!state.lighting?.follow_accent || state.lighting.external || lightingRequestRunning) return;
    // Only the colour changed; do not overwrite a newer brightness or mode selection.
    state.lighting.color = payload.color;
    state.lighting.effect = payload.effect;
    drawEffects();
    drawLighting();
});

$("external").onchange = async () => {
    try {
        state.lighting = await invoke("set_external", {external: $("external").checked});
        drawEffects();
        drawLighting();
        say(
            state.lighting.external
                ? "the lights are left to the program that manages them"
                : "OpenGG paints the lights again",
        );
    } catch (reason) {
        say(reason);
    } finally {
        drawLighting();
    }
};

const oledPencil = OledPencil.attach($("oled"), {
    image: () => state.oled,
    preview: (pixels) => drawOled(pixels),
    commit: (pixels) => {
        oledSource = null;
        return writeOled(pixels);
    },
    drawing: (active) => {
        state.oledDrawing = active;
        document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: active}));
    },
    onError: say,
});

$("oled-clear").onclick = () => {
    if (!state.oled) return;
    oledSource = null;
    writeOled(state.oled.pixels.map(() => false));
};
$("oled-invert").onclick = () => {
    if (!state.oled) return;
    if (oledSource) {
        oledSource.inverted = !oledSource.inverted;
        return writeOledSource();
    }
    return state.oled.frames
        ? writeOledAnimation(state.oled.frames.map((frame) => frame.map((on) => !on)))
        : writeOled(state.oled.pixels.map((on) => !on));
};
$("oled-reset").onclick = () => {
    if (!state.oled) return;
    oledSource = null;
    writeOled(OledImage.logo());
};

/* Dithering and Contrast: the editor shows the change as the slider moves; the keyboard gets it on release. */
$("oled-dither").checked = oledConvert.dither;
$("oled-contrast").value = oledConvert.contrast;
$("oled-contrast-value").textContent = String(oledConvert.contrast);
$("oled-dither").onchange = () => {
    oledConvert.dither = $("oled-dither").checked;
    localStorage.setItem("oled-dither", oledConvert.dither ? "on" : "off");
    if (oledSource) void writeOledSource();
};
$("oled-contrast").oninput = () => {
    oledAdjusting = true;
    oledConvert.contrast = parseInt($("oled-contrast").value, 10) || 0;
    $("oled-contrast-value").textContent = String(oledConvert.contrast);
    if (oledSource) paintOled(OledImage.convert(oledSource.grey[0], oledConvert).map((on) => on !== !!oledSource.inverted));
};
$("oled-contrast").onchange = () => {
    oledAdjusting = false;
    localStorage.setItem("oled-contrast", String(oledConvert.contrast));
    if (oledSource) void writeOledSource();
};
$("oled-load").onclick = () => $("oled-file").click();
$("oled-file").onchange = async () => {
    const file = $("oled-file").files?.[0];
    $("oled-file").value = "";
    if (!file || !state.oled) return;
    for (const id of ["oled-load", "oled-clear", "oled-invert", "oled-reset", "oled-dither", "oled-contrast"]) $(id).disabled = true;
    $("oled").inert = true;
    document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: true}));
    try {
        // An animated GIF plays as an animation; any other picture is drawn as it is.
        oledSource = {grey: await OledImage.load(file), inverted: false};
        await writeOledSource();
    } catch (reason) {
        say(reason);
    } finally {
        drawOled();
        document.dispatchEvent(new CustomEvent("oledimagebusy", {detail: false}));
    }
};

init().catch((reason) => say(reason));
