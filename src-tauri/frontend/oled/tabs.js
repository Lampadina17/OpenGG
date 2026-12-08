/* Both OLED mode and the selected statistic control the daemon's live screen writer. */
(() => {
    const tabs = [...document.querySelectorAll("[data-oled-view]")];
    const panels = ["monitor", "profile", "keyboard"].map((name) => document.getElementById(`oled-view-${name}`));
    const source = document.getElementById("stats-screen");
    const list = document.getElementById("stats-screen-tabs");
    const preview = document.getElementById("stats-preview-panel");
    const error = document.getElementById("oled-mode-error");
    let signature = "";
    let switching = false;
    let imageBusy = false;
    let initialized = false;

    async function navigate(event, buttons, current, activate) {
        const enabled = buttons.filter((button) => !button.disabled);
        const index = enabled.indexOf(current);
        let next;
        if (event.key === "ArrowRight") next = enabled[(index + 1) % enabled.length]; else if (event.key === "ArrowLeft") next = enabled[(index + enabled.length - 1) % enabled.length]; else if (event.key === "Home") next = enabled[0]; else if (event.key === "End") next = enabled.at(-1); else return;
        event.preventDefault();
        if (next) {
            await activate(next);
            next.focus({preventScroll: true});
        }
    }

    function showView(next) {
        for (const tab of tabs) {
            const selected = tab === next;
            tab.setAttribute("aria-selected", String(selected));
            tab.tabIndex = selected ? 0 : -1;
        }
        for (const panel of panels) panel.hidden = panel.id !== next.getAttribute("aria-controls");
        document.dispatchEvent(new Event("oledviewchange"));
    }

    function setSwitching(active) {
        switching = active;
        for (const tab of tabs) tab.disabled = active || imageBusy;
        renderScreens();
    }

    function showScreen(screen) {
        source.value = screen;
        source.dispatchEvent(new Event("change", {bubbles: true}));
        renderScreens();
    }

    async function selectView(next) {
        if (switching || imageBusy) return;
        setSwitching(true);
        error.hidden = true;
        try {
            await window.__TAURI__.core.invoke("set_oled_mode", {
                mode: next.dataset.oledView, screen: source.value || "auto",
            });
            showView(next);
        } catch (reason) {
            error.textContent = String(reason);
            error.hidden = false;
        } finally {
            setSwitching(false);
        }
    }

    async function initialize() {
        if (initialized || switching || imageBusy || !document.getElementById("page-oled").classList.contains("is-on")) return;
        setSwitching(true);
        try {
            const state = await window.__TAURI__.core.invoke("oled_mode");
            showScreen(state.screen);
            const selected = tabs.find((tab) => tab.dataset.oledView === state.mode);
            if (selected) showView(selected);
            initialized = true;
            error.hidden = true;
        } catch (reason) {
            error.textContent = String(reason);
            error.hidden = false;
        } finally {
            setSwitching(false);
        }
    }

    new MutationObserver(initialize).observe(document.getElementById("page-oled"), {
        attributes: true, attributeFilter: ["class"],
    });
    void initialize();
    document.addEventListener("oledimagebusy", (event) => {
        imageBusy = event.detail;
        for (const tab of tabs) tab.disabled = switching || imageBusy;
        renderScreens();
    });
    for (const tab of tabs) {
        tab.addEventListener("click", () => selectView(tab));
        tab.addEventListener("keydown", (event) => navigate(event, tabs, tab, selectView));
    }

    async function selectScreen(button) {
        if (source.disabled || button.disabled || switching || imageBusy) return;
        setSwitching(true);
        error.hidden = true;
        try {
            await window.__TAURI__.core.invoke("set_oled_mode", {
                mode: "monitor", screen: button.dataset.screen,
            });
            showScreen(button.dataset.screen);
        } catch (reason) {
            error.textContent = String(reason);
            error.hidden = false;
        } finally {
            setSwitching(false);
        }
    }

    function renderScreens() {
        const entries = [...source.options];
        const next = JSON.stringify(entries.map((option) => [option.value, option.textContent]));
        if (next !== signature) {
            signature = next;
            const focused = list.contains(document.activeElement) ? document.activeElement.dataset.screen : null;
            list.replaceChildren(...entries.map((option, index) => {
                const button = document.createElement("button");
                button.type = "button";
                button.className = "binding-tab";
                button.id = `stats-screen-tab-${index}`;
                button.dataset.screen = option.value;
                button.textContent = option.value === "auto" ? "Auto" : option.textContent === "TEMP." ? "Temperature" : option.textContent;
                button.title = option.value === "auto" ? "Cycle statistics on the keyboard" : `Show ${option.textContent} on the keyboard`;
                button.setAttribute("role", "tab");
                button.setAttribute("aria-controls", "stats-preview-panel");
                button.addEventListener("click", () => selectScreen(button));
                button.addEventListener("keydown", (event) => navigate(event, [...list.children], button, selectScreen));
                return button;
            }));
            if (focused) [...list.children].find((button) => button.dataset.screen === focused)?.focus({preventScroll: true});
        }
        let active;
        for (const button of list.children) {
            const selected = button.dataset.screen === source.value;
            button.disabled = source.disabled || switching || imageBusy;
            button.setAttribute("aria-selected", String(selected));
            button.tabIndex = selected ? 0 : -1;
            if (selected) active = button;
        }
        if (active) {
            preview.setAttribute("aria-labelledby", active.id);
            preview.removeAttribute("aria-label");
        } else {
            preview.removeAttribute("aria-labelledby");
            preview.setAttribute("aria-label", "Statistics preview");
        }
    }

    source.addEventListener("change", renderScreens);
    new MutationObserver(renderScreens).observe(source, {
        childList: true, subtree: true, attributes: true, attributeFilter: ["disabled"],
    });
    renderScreens();
})();
