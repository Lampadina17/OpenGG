/* Theme preference and system accent are independent of the device editor. */
const Theme = (() => {
    const themes = ["auto", "light", "dark"];

    function luminance(rgb) {
        const linear = rgb.map((channel) => {
            const value = channel / 255;
            return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
        });
        return linear[0] * 0.2126 + linear[1] * 0.7152 + linear[2] * 0.0722;
    }

    function mix(rgb, target, amount) {
        return rgb.map((channel) => Math.round(channel + (target - channel) * amount));
    }

    function accessibleAccent(rgb, light) {
        const background = light ? [245, 245, 245] : [30, 30, 30];
        const backgroundLuminance = luminance(background);
        const contrast = (color) => {
            const value = luminance(color);
            return (Math.max(value, backgroundLuminance) + 0.05) /
                (Math.min(value, backgroundLuminance) + 0.05);
        };
        if (contrast(rgb) >= 4.5 && (light ? luminance(rgb) < backgroundLuminance : luminance(rgb) > backgroundLuminance)) return rgb;

        const target = light ? 0 : 255;
        let low = 0;
        let high = 1;
        for (let i = 0; i < 12; i++) {
            const middle = (low + high) / 2;
            if (contrast(mix(rgb, target, middle)) >= 4.5) high = middle;
            else low = middle;
        }
        return mix(rgb, target, high);
    }

    const hex = (rgb) => "#" + rgb.map((channel) => channel.toString(16).padStart(2, "0")).join("");

    function start({window, document, invoke}) {
        const root = document.documentElement;
        const systemTheme = window.matchMedia("(prefers-color-scheme: light)");
        let theme = "auto";
        let accentRevision = 0;
        let systemAccent = null;

        try {
            theme = window.localStorage.getItem("opengg-theme") || "auto";
        } catch {
            // Storage can be unavailable in a restricted WebView.
        }
        if (!themes.includes(theme)) theme = "auto";
        // The window takes the system accent unless the user turned that off in Settings.
        let useAccent = true;
        try {
            useAccent = window.localStorage.getItem("opengg-window-accent") !== "off";
        } catch {
            // As for the theme.
        }

        function apply() {
            root.dataset.theme = theme === "auto" ? (systemTheme.matches ? "light" : "dark") : theme;
            applyAccent();
            try {
                window.localStorage.setItem("opengg-theme", theme);
            } catch {
                // The selected theme remains active for this session.
            }
        }

        function applyAccent() {
            // Off: OpenGG's own blue, not the WebView's AccentColor either.
            if (!useAccent) root.style.setProperty("--system-accent", "#4285d4");
            else if (systemAccent) root.style.setProperty("--system-accent", hex(systemAccent));
            else root.style.removeProperty("--system-accent");
            if (!systemAccent || !useAccent) {
                root.style.removeProperty("--accent");
                root.style.removeProperty("--accent-hi");
                return;
            }
            const light = root.dataset.theme === "light";
            const accent = accessibleAccent(systemAccent, light);
            root.style.setProperty("--accent", hex(accent));
            root.style.setProperty("--accent-hi", hex(mix(accent, light ? 0 : 255, 0.15)));
        }

        async function refreshAccent() {
            const revision = ++accentRevision;
            try {
                const color = await invoke("system_accent");
                if (revision !== accentRevision) return;
                if (Array.isArray(color) && color.length === 3 && color.every((channel) => Number.isInteger(channel) && channel >= 0 && channel <= 255)) {
                    systemAccent = color;
                } else {
                    systemAccent = null;
                }
                applyAccent();
            } catch (error) {
                if (revision !== accentRevision) return;
                systemAccent = null;
                applyAccent();
                console.warn("System accent unavailable:", error);
            }
        }

        apply();
        systemTheme.addEventListener("change", () => {
            if (theme === "auto") apply();
        });
        void refreshAccent();
        window.addEventListener("focus", refreshAccent);

        // The Settings page drives the theme and the accent of the window.
        return {
            theme: () => theme,
            setTheme(next) {
                if (!themes.includes(next)) return;
                theme = next;
                apply();
            },
            windowAccent: () => useAccent,
            setWindowAccent(on) {
                useAccent = !!on;
                try {
                    window.localStorage.setItem("opengg-window-accent", useAccent ? "on" : "off");
                } catch {
                    // The choice remains active for this session.
                }
                applyAccent();
            },
        };
    }

    return {start};
})();
