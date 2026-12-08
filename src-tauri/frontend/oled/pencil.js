/* Preview each stroke locally; send a single bitmap when the pointer is released. */
const OledPencil = (() => {
    function line(pixels, width, from, to, value) {
        let {x, y} = from;
        const dx = Math.abs(to.x - x);
        const dy = -Math.abs(to.y - y);
        const sx = x < to.x ? 1 : -1;
        const sy = y < to.y ? 1 : -1;
        let error = dx + dy;
        while (true) {
            pixels[y * width + x] = value;
            if (x === to.x && y === to.y) break;
            const twice = 2 * error;
            if (twice >= dy) {
                error += dy;
                x += sx;
            }
            if (twice <= dx) {
                error += dx;
                y += sy;
            }
        }
    }

    function attach(canvas, {image, preview, commit, drawing, onError}) {
        let stroke = null;
        let saving = false;

        function point(event) {
            const box = canvas.getBoundingClientRect();
            if (!box.width || !box.height) return null;
            const x = Math.floor((event.clientX - box.left) * canvas.width / box.width);
            const y = Math.floor((event.clientY - box.top) * canvas.height / box.height);
            return x >= 0 && x < canvas.width && y >= 0 && y < canvas.height ? {x, y} : null;
        }

        function paint(event) {
            const next = point(event);
            if (next) line(stroke.pixels, canvas.width, stroke.last || next, next, stroke.value);
            // Do not join disconnected segments across an excursion outside the canvas.
            stroke.last = next;
        }

        function detach() {
            const finished = stroke;
            stroke = null;
            if (canvas.hasPointerCapture(finished.id)) canvas.releasePointerCapture(finished.id);
            drawing(false);
            return finished;
        }

        function cancel() {
            if (!stroke) return;
            detach();
            preview();
        }

        canvas.addEventListener("pointerdown", (event) => {
            if (stroke || saving || canvas.inert || event.isPrimary === false || ![0, 2].includes(event.button)) return;
            const current = image();
            const start = point(event);
            if (!current || !start) return;
            event.preventDefault();
            canvas.setPointerCapture(event.pointerId);
            stroke = {id: event.pointerId, pixels: current.pixels.slice(), last: start, value: event.button !== 2};
            drawing(true);
            paint(event);
            preview(stroke.pixels);
        });

        canvas.addEventListener("pointermove", (event) => {
            if (!stroke || stroke.id !== event.pointerId) return;
            event.preventDefault();
            const samples = event.getCoalescedEvents?.() || [];
            for (const sample of samples) paint(sample);
            paint(event);
            preview(stroke.pixels);
        });

        canvas.addEventListener("pointerup", async (event) => {
            if (!stroke || stroke.id !== event.pointerId) return;
            event.preventDefault();
            paint(event);
            const finished = detach();
            saving = true;
            try {
                await commit(finished.pixels);
            } catch (error) {
                onError(error);
            } finally {
                saving = false;
                preview();
            }
        });

        for (const type of ["pointercancel", "lostpointercapture"]) {
            canvas.addEventListener(type, (event) => {
                if (stroke?.id === event.pointerId) cancel();
            });
        }
        canvas.addEventListener("contextmenu", (event) => event.preventDefault());
        return {cancel};
    }

    return {attach, line};
})();
