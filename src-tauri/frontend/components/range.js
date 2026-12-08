/* Every slider of the app (input type=range) draws its filled part by itself.
 *
 * The track's colour stops at --pct (style.css). This keeps --pct right for every slider, wherever it is and
 * however its value changes: dragged by the user, set by a page (`input.value = …`), or present when the page
 * loads. No page has to remember to refresh a slider.
 */
(() => {
    function fill(input) {
        const min = parseFloat(input.min) || 0;
        const max = input.max === "" ? 100 : parseFloat(input.max);
        const value = parseFloat(input.value);
        const part = max > min ? ((value - min) / (max - min)) * 100 : 0;
        input.style.setProperty("--pct", part.toFixed(2) + "%");
    }
    const isRange = (node) => node instanceof HTMLInputElement && node.type === "range";

    // Set by a page.
    const value = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    Object.defineProperty(HTMLInputElement.prototype, "value", {
        ...value,
        set(next) {
            value.set.call(this, next);
            if (this.type === "range") fill(this);
        },
    });
    // Dragged by the user.
    document.addEventListener("input", (event) => {
        if (isRange(event.target)) fill(event.target);
    }, true);
    // Present when the page loads.
    const all = () => document.querySelectorAll('input[type="range"]').forEach(fill);
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", all);
    else all();
})();
