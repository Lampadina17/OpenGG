const WindowControls = (() => {
    function attach(document, appWindow) {
        for (const [id, action] of [["window-minimize", "minimize"], ["window-maximize", "toggleMaximize"], ["window-close", "close"],]) {
            document.getElementById(id).addEventListener("click", () => {
                appWindow[action]().catch((error) => console.error("Window action failed:", error));
            });
        }
    }

    return {attach};
})();
