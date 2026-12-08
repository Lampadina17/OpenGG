/* Telemetry preview and explicit CPU helper setup. No keyboard/profile writer is called here. */
(() => {
    const page = document.getElementById("page-oled");
    const screens = document.getElementById("stats-screen");
    const canvas = document.getElementById("stats-oled");
    const status = document.getElementById("stats-status");
    const cpuSetup = document.getElementById("cpu-sensor-setup");
    const cpuSetupButton = document.getElementById("enable-cpu-sensors");
    const setupDialog = document.getElementById("cpu-setup-dialog");
    const setupDialogTitle = document.getElementById("cpu-setup-dialog-title");
    const setupDialogMessage = document.getElementById("cpu-setup-dialog-message");
    const setupDialogNote = document.getElementById("cpu-setup-dialog-note");
    const setupDialogOk = document.getElementById("cpu-setup-dialog-ok");
    let setupPendingUntil = 0;
    let setupStartedAt = 0;
    let setupError = "";
    let setupBusy = false;
    let pawnioRequired = false;
    let openingWebsite = false;
    let timer;
    let displayTimer;
    let displayFrame = null;
    let displayError = "";
    let samplingError = "";
    let generation = 0;
    const screenIcons = new Map([["UPDATE-GPU-STATS", 28], ["UPDATE-CPU-STATS", 27], ["UPDATE-RAM-STATS", 29], ["UPDATE-TEMP-STATS", 43],]);

    function visible() {
        return page.classList.contains("is-on") && !document.hidden && !document.getElementById("oled-view-monitor").hidden;
    }

    function render() {
        const live = displayFrame && Date.now() - displayFrame.written_at_ms <= displayFrame.max_age_ms;
        const matchesSelection = screens.value === "auto" || displayFrame?.icon === screenIcons.get(screens.value);
        const chosen = live && matchesSelection ? {bytes: displayFrame.bytes, title: displayFrame.device} : null;
        status.textContent = setupError || displayError || samplingError;
        status.setAttribute("role", setupError ? "alert" : "status");
        status.hidden = setupDialog.open || !status.textContent;
        if (!chosen) {
            canvas.getContext("2d").clearRect(0, 0, canvas.width, canvas.height);
            canvas.setAttribute("aria-label", "Waiting for the selected screen to be sent to the keyboard");
            return;
        }
        if (!Array.isArray(chosen.bytes) || chosen.bytes.length !== 640) throw new Error("Invalid OLED bitmap.");
        const context = canvas.getContext("2d");
        const image = context.createImageData(128, 40);
        for (let index = 0; index < 128 * 40; index++) {
            const on = (chosen.bytes[index >> 3] & (0x80 >> (index & 7))) !== 0;
            const shade = on ? 240 : 12;
            image.data.set([shade, shade, shade, 255], index * 4);
        }
        context.putImageData(image, 0, 0);
        canvas.setAttribute("aria-label", `${chosen.title} — last successfully sent OLED frame`);
    }

    async function pollDisplay(epoch) {
        if (epoch !== generation || !visible()) return;
        try {
            const frame = await window.__TAURI__.core.invoke("oled_display_snapshot");
            if (epoch !== generation) return;
            displayFrame = frame;
            displayError = "";
        } catch (error) {
            if (epoch !== generation) return;
            displayFrame = null;
            displayError = `OLED sync unavailable: ${String(error)}`;
        }
        if (epoch !== generation || !visible()) return;
        render();
        displayTimer = setTimeout(() => pollDisplay(epoch), 250);
    }

    async function poll(epoch) {
        if (epoch !== generation || !visible()) return;
        let delay = 1000;
        try {
            const snapshot = await window.__TAURI__.core.invoke("system_monitor_snapshot", {
                gpu: null,
            });
            if (epoch !== generation || !visible()) return;
            if (snapshot.width !== 128 || snapshot.height !== 40) throw new Error("Invalid OLED dimensions.");
            samplingError = "";
            if (snapshot.cpu_sensor_state === "starting") {
                setupPendingUntil = Date.now() + 60_000;
            } else if (Date.now() - setupStartedAt > 3000 && ["driver_unavailable", "administrator_required", "sensor_error", "no_sensor"].includes(snapshot.cpu_sensor_state)) {
                setupPendingUntil = 0;
            }
            cpuSetup.hidden = !snapshot.cpu_setup_needed && setupPendingUntil === 0;
            if (!snapshot.cpu_setup_needed && snapshot.warnings?.every((warning) => !warning.startsWith("CPU temperature"))) {
                setupPendingUntil = 0;
                cpuSetup.hidden = true;
            }
            if (setupPendingUntil && Date.now() >= setupPendingUntil) setupPendingUntil = 0;
            cpuSetupButton.disabled = setupBusy || setupPendingUntil > Date.now();
            cpuSetupButton.textContent = setupBusy ? "Checking PawnIO…" : cpuSetupButton.disabled ? "Starting sensors…" : "Enable CPU sensors";
            canvas.title = ["Last frame sent to the keyboard, not hardware read-back.", ...(snapshot.warnings || []),].join("\n");
            render();
        } catch (error) {
            if (epoch !== generation) return;
            samplingError = `Sampling failed; retrying in 5 seconds: ${String(error)}`;
            render();
            delay = 5000;
        } finally {
            if (epoch === generation && visible()) timer = setTimeout(() => poll(epoch), delay);
        }
    }

    function pauseOrResume() {
        clearTimeout(timer);
        clearTimeout(displayTimer);
        generation++;
        if (visible()) {
            screens.disabled = false;
            void pollDisplay(generation);
            void poll(generation);
        } else {
            screens.disabled = true;
            status.textContent = "";
            status.hidden = true;
        }
    }

    /* Start CPU sensors automatically: a scheduled task, set up with one UAC prompt. */
    const taskRow = document.getElementById("cpu-sensor-task-row");
    const taskSwitch = document.getElementById("cpu-sensor-task");
    const taskNote = document.getElementById("cpu-sensor-task-note");
    const TASK_NOTES = {
        off: "Asks for permission each time",
        on: "Starts with OpenGG, no prompt",
        outdated: "Set up by another version: turn on again to update",
    };
    async function loadTask() {
        try {
            const task = await window.__TAURI__.core.invoke("cpu_sensor_task");
            taskRow.hidden = task === "unsupported";
            taskSwitch.checked = task === "on";
            taskNote.textContent = TASK_NOTES[task] ?? "";
            taskRow.classList.toggle("is-warning", task === "outdated");
        } catch (error) {
            taskRow.hidden = true;
        }
    }
    taskSwitch.addEventListener("change", async () => {
        const on = taskSwitch.checked;
        taskSwitch.disabled = true;
        taskNote.textContent = on ? "Waiting for Windows…" : "Removing…";
        try {
            await window.__TAURI__.core.invoke("set_cpu_sensor_task", {on});
            await loadTask();
        } catch (error) {
            await loadTask();
            taskNote.textContent = typeof error?.message === "string" ? error.message : String(error);
            taskRow.classList.add("is-warning");
        } finally {
            taskSwitch.disabled = false;
        }
    });
    void loadTask();

    screens.addEventListener("change", () => {
        displayFrame = null;
        render();
    });
    cpuSetupButton.addEventListener("click", async () => {
        if (setupBusy || setupDialog.open || setupPendingUntil > Date.now()) return;
        setupBusy = true;
        cpuSetupButton.disabled = true;
        cpuSetupButton.textContent = "Checking PawnIO…";
        try {
            setupError = "";
            status.title = "";
            render();
            // Clicking the button is explicit consent; the prerequisite check runs in Rust
            // before elevation. Missing PawnIO uses a WebView dialog, never a native dialog.
            await window.__TAURI__.core.invoke("enable_cpu_sensors", {confirmed: true});
            setupStartedAt = Date.now();
            setupPendingUntil = Date.now() + 60_000;
        } catch (error) {
            setupPendingUntil = 0;
            setupError = typeof error?.message === "string" ? error.message : String(error);
            status.title = setupError;
            render();
            pawnioRequired = /pawnio/i.test(setupError);
            setupDialogTitle.textContent = pawnioRequired ? "PawnIO setup required" : "CPU sensors unavailable";
            setupDialogMessage.textContent = setupError;
            setupDialogNote.textContent = pawnioRequired
                ? "OK opens pawnio.eu in your browser. No installer will be started automatically."
                : "No drivers are installed automatically.";
            setupDialogOk.title = pawnioRequired ? "Open the official PawnIO website" : "Close notification";
            if (!setupDialog.open) setupDialog.showModal();
            render();
        } finally {
            setupBusy = false;
            cpuSetupButton.disabled = setupPendingUntil > Date.now();
            cpuSetupButton.textContent = cpuSetupButton.disabled ? "Starting sensors…" : "Enable CPU sensors";
        }
    });
    document.getElementById("cpu-setup-dialog-close").addEventListener("click", () => {
        if (!openingWebsite) setupDialog.close();
    });
    setupDialog.addEventListener("close", () => {
        render();
        cpuSetupButton.focus();
    });
    setupDialog.addEventListener("cancel", (event) => {
        if (openingWebsite) event.preventDefault();
    });
    setupDialog.addEventListener("click", (event) => {
        if (openingWebsite || event.target !== setupDialog) return;
        const bounds = setupDialog.getBoundingClientRect();
        if (event.clientX < bounds.left || event.clientX > bounds.right ||
            event.clientY < bounds.top || event.clientY > bounds.bottom) setupDialog.close();
    });
    setupDialogOk.addEventListener("click", async () => {
        if (openingWebsite) return;
        if (!pawnioRequired) {
            setupDialog.close();
            return;
        }
        openingWebsite = true;
        setupDialogOk.disabled = true;
        try {
            // Fixed official URL, opened by Rust only in response to this explicit click.
            await window.__TAURI__.core.invoke("open_pawnio_website");
            setupDialog.close();
        } catch (error) {
            const detail = typeof error?.message === "string" ? error.message : String(error);
            setupDialogNote.textContent = `Could not open your browser. Visit https://pawnio.eu/ manually. ${detail}`;
        } finally {
            openingWebsite = false;
            setupDialogOk.disabled = false;
        }
    });
    document.addEventListener("visibilitychange", pauseOrResume);
    document.addEventListener("oledviewchange", pauseOrResume);
    new MutationObserver(pauseOrResume).observe(page, {attributes: true, attributeFilter: ["class"]});
    pauseOrResume();
})();
