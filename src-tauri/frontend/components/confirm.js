/* The confirmation popup of the app, in the style of its other popups (cpu-setup-dialog).
 *
 *     const ok = await window.Confirm.ask({
 *         eyebrow: "CONFIG 1",                   // optional
 *         title: "Write to the keyboard",
 *         message: "Write these changes?",
 *         warning: "This can …",                // optional: a yellow box with a warning icon
 *         items: ["A → B", "META + J → Mute"],   // optional: a list under the message
 *         note: "The keyboard …",                // optional: the small print under a rule
 *         confirm: "Write",                      // the label of the button that goes ahead
 *         cancel: "Cancel",                      // optional
 *     });
 *
 * Resolves true when the user goes ahead, false on Cancel, Escape or the close button. One popup at a time:
 * a second ask while one is open answers the first with false.
 */
(() => {
    let box = null;
    let answer = null;

    function element(tag, className, id) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (id) node.id = id;
        return node;
    }

    function build() {
        box = element("dialog", "cpu-setup-dialog confirm-dialog", "confirm-dialog");
        box.setAttribute("role", "alertdialog");
        box.setAttribute("aria-labelledby", "confirm-dialog-title");
        box.setAttribute("aria-describedby", "confirm-dialog-message");
        const close = element("button", "cpu-setup-dialog-close");
        close.type = "button";
        close.setAttribute("aria-label", "Cancel");
        close.textContent = "×";
        close.onclick = () => settle(false);
        const eyebrow = element("p", "eyebrow", "confirm-dialog-eyebrow");
        const title = element("h2", "", "confirm-dialog-title");
        const message = element("p", "cpu-setup-dialog-message", "confirm-dialog-message");
        const warning = element("div", "confirm-dialog-warning", "confirm-dialog-warning");
        warning.setAttribute("role", "note");
        // A triangle with an exclamation mark, in the text colour of the box.
        warning.innerHTML =
            '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" ' +
            'stroke-linejoin="round" aria-hidden="true"><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 ' +
            '1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><line x1="12" y1="9" x2="12" y2="13"/><line x1="12" y1="17" ' +
            'x2="12.01" y2="17"/></svg><span id="confirm-dialog-warning-text"></span>';
        const items = element("ul", "confirm-dialog-items", "confirm-dialog-items");
        const note = element("p", "cpu-setup-dialog-note", "confirm-dialog-note");
        const actions = element("div", "cpu-setup-dialog-actions");
        const cancel = element("button", "button", "confirm-dialog-cancel");
        cancel.type = "button";
        cancel.onclick = () => settle(false);
        const ok = element("button", "button button-primary", "confirm-dialog-ok");
        ok.type = "button";
        ok.onclick = () => settle(true);
        actions.append(cancel, ok);
        box.append(close, eyebrow, title, message, warning, items, note, actions);
        // Escape closes the dialog: that is a Cancel.
        box.addEventListener("cancel", (event) => {
            event.preventDefault();
            settle(false);
        });
        document.body.appendChild(box);
    }

    function settle(value) {
        const done = answer;
        answer = null;
        if (box?.open) box.close();
        done?.(value);
    }

    function ask({eyebrow = "", title, message = "", warning = "", items = [], note = "", confirm = "OK", cancel = "Cancel"}) {
        if (!box) build();
        settle(false);
        box.querySelector("#confirm-dialog-eyebrow").textContent = eyebrow;
        box.querySelector("#confirm-dialog-eyebrow").hidden = !eyebrow;
        box.querySelector("#confirm-dialog-title").textContent = title;
        box.querySelector("#confirm-dialog-message").textContent = message;
        box.querySelector("#confirm-dialog-message").hidden = !message;
        box.querySelector("#confirm-dialog-warning-text").textContent = warning;
        box.querySelector("#confirm-dialog-warning").hidden = !warning;
        const list = box.querySelector("#confirm-dialog-items");
        list.textContent = "";
        for (const text of items) {
            const item = document.createElement("li");
            item.textContent = text;
            list.appendChild(item);
        }
        list.hidden = items.length === 0;
        box.querySelector("#confirm-dialog-note").textContent = note;
        box.querySelector("#confirm-dialog-note").hidden = !note;
        box.querySelector("#confirm-dialog-ok").textContent = confirm;
        box.querySelector("#confirm-dialog-cancel").textContent = cancel;
        return new Promise((resolve) => {
            answer = resolve;
            box.showModal();
            box.querySelector("#confirm-dialog-ok").focus();
        });
    }

    window.Confirm = {ask};
})();
