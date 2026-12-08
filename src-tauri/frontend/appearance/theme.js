/* Theme preference and system accent are independent of the device editor. */
const Theme = (() => {
    const themes = ["auto", "light", "dark"];
    const marks = {
        auto: '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/></svg>',
        light: '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M19.1 4.9l-1.4 1.4M6.3 17.7l-1.4 1.4"/></svg>',
        dark: '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5a8.5 8.5 0 1 0 11 11Z"/></svg>',
    };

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
        const button = document.getElementById("theme");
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

        function apply() {
            root.dataset.theme = theme === "auto" ? (systemTheme.matches ? "light" : "dark") : theme;
            applyAccent();
            button.innerHTML = marks[theme];
            button.title = theme === "auto" ? "The theme of the system" : theme === "light" ? "Light" : "Dark";
            button.setAttribute("aria-label", `Theme: ${button.title}. Change theme`);
            try {
                window.localStorage.setItem("opengg-theme", theme);
            } catch {
                // The selected theme remains active for this session.
            }
        }

        function applyAccent() {
            if (!systemAccent) {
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
                    root.style.setProperty("--system-accent", hex(color));
                } else {
                    systemAccent = null;
                    root.style.removeProperty("--system-accent");
                }
                applyAccent();
            } catch (error) {
                if (revision !== accentRevision) return;
                systemAccent = null;
                root.style.removeProperty("--system-accent");
                applyAccent();
                console.warn("System accent unavailable:", error);
            }
        }

        apply();
        systemTheme.addEventListener("change", () => {
            if (theme === "auto") apply();
        });
        button.onclick = () => {
            theme = themes[(themes.indexOf(theme) + 1) % themes.length];
            apply();
        };
        void refreshAccent();
        window.addEventListener("focus", refreshAccent);
    }

    return {start};
})();
