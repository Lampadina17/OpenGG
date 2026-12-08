/* Raster images only. Conversion happens locally; no paths or image URLs cross IPC. */
const OledImage = (() => {
    // Monochrome wordmark from docs/reconstructed/assets/ui-icons/app-logo-steelseries.png.
    // Cropped to its artwork, scaled to 124 × 18, centred on the 128 × 40 display.
    function logo() {
        const rows = ["00000000000000000000000000000000", "001c00001c000000300000000c000000", "001c00001c000000700000000c000000", "061c00001c0000007000000000000000", "067f00001c0200007000040000000000", "00ff80fe7f1fc1fc71fc3f8eee3f07f0", "01e3c1ff7f3fe3fe73de7bcfee7b8f78", "0380e3c71c70e38f770e60ef0ee1cc38", "031c63c01c7077077380e0ee0ec0ce00", "1f3e71fc1cfff7ff73f0ffee0cffefc0", "3f3670ff1cfff7ff71fcffee0cffe7f8", "1f3e700f9cf00700701ee00e0cc00078", "031ce0039c7007007006e00e0cc0001c", "0380e3c39c78e387770670ee0ee0dc1c", "01e3c1ff1f3fe3fe73fe7fce0e7fcff8", "00ff80fe0f1fc1fc71fc3f8e0e3f07f0", "007f0000000000000000000000000000", "00000000000000000000000000000000",];
        const pixels = Array(128 * 40).fill(false);
        rows.forEach((row, y) => {
            for (let column = 0; column < 16; column++) {
                const byte = parseInt(row.slice(column * 2, column * 2 + 2), 16);
                for (let bit = 0; bit < 8; bit++) {
                    pixels[(y + 11) * 128 + column * 8 + bit] = (byte & (0x80 >> bit)) !== 0;
                }
            }
        });
        return pixels;
    }

    /* One picture, fitted into 128 × 40 on black: its colours, and where the picture sits. */
    function fit(source, width, height) {
        const canvas = document.createElement("canvas");
        canvas.width = 128;
        canvas.height = 40;
        const context = canvas.getContext("2d");
        context.fillStyle = "#000";
        context.fillRect(0, 0, 128, 40);
        const scale = Math.min(128 / width, 40 / height);
        const w = Math.max(1, Math.round(width * scale));
        const h = Math.max(1, Math.round(height * scale));
        const x = Math.floor((128 - w) / 2);
        const y = Math.floor((40 - h) / 2);
        context.drawImage(source, x, y, w, h);
        return {data: context.getImageData(0, 0, 128, 40).data, x, y, w, h};
    }

    /* Colours to grey levels, so that what stands out from the background stays visible. The plain brightness of
       a colour (GG's luminance) loses saturated colours: pure red is 54 of 255 and pure blue 18, so on black they
       vanish. Instead, on a dark background each pixel counts as its brightest channel (red, green and blue all
       light up), and on a light one as its darkest (they all stand out dark). The background is read once, from
       the edge of the first picture, so every frame of an animation is treated alike. */
    function toGrey(pictures) {
        const first = pictures[0];
        let sum = 0;
        let count = 0;
        for (let x = first.x; x < first.x + first.w; x++) {
            for (let y = first.y; y < first.y + first.h; y++) {
                if (x !== first.x && x !== first.x + first.w - 1 && y !== first.y && y !== first.y + first.h - 1) continue;
                const offset = (y * 128 + x) * 4;
                const data = first.data;
                sum += .2126 * data[offset] + .7152 * data[offset + 1] + .0722 * data[offset + 2];
                count++;
            }
        }
        const dark = !count || sum / count < 128;
        return pictures.map(({data}) => {
            const grey = new Float32Array(128 * 40);
            for (let index = 0; index < grey.length; index++) {
                const offset = index * 4;
                const r = data[offset];
                const g = data[offset + 1];
                const b = data[offset + 2];
                grey[index] = dark ? Math.max(r, g, b) : Math.min(r, g, b);
            }
            return grey;
        });
    }

    /* Grey levels to the screen's pixels. Contrast (-20 to 100) bends the greys on an S curve around the middle
       grey: black and white stay as they are, so a black background never turns into dots, and the shades in
       between move towards the middle (below 0) or towards black and white (above 0).
       Dithering is GG's own (getBitmapFromCanvas): Atkinson, rows in a serpentine, each pixel lit above 127 and
       an eighth of its error passed to six neighbours. Without it, each pixel is lit above 127 alone. */
    function curve(value, contrast) {
        const k = 2 ** (Math.max(-20, Math.min(100, contrast)) / 40);
        const x = Math.max(0, Math.min(1, value / 255));
        const y = x < .5 ? .5 * (2 * x) ** k : 1 - .5 * (2 * (1 - x)) ** k;
        return y * 255;
    }

    function convert(grey, {dither = true, contrast = 0} = {}) {
        // Clamped bytes, as GG keeps them: an error added past white or black stops there.
        const level = Uint8ClampedArray.from(grey, (value) => curve(value, contrast));
        const pixels = new Array(128 * 40).fill(false);
        for (let y = 0; y < 40; y++) {
            const step = y & 1 ? -1 : 1;
            for (let n = 0; n < 128; n++) {
                const x = step === 1 ? n : 127 - n;
                const index = y * 128 + x;
                const lit = level[index] > 127;
                pixels[index] = lit;
                if (!dither) continue;
                const error = Math.floor((level[index] - (lit ? 255 : 0)) / 8);
                if (!error) continue;
                for (const [dx, dy] of [[step, 0], [2 * step, 0], [-step, 1], [0, 1], [step, 2], [0, 2]]) {
                    const nx = x + dx;
                    const ny = y + dy;
                    if (nx >= 0 && nx < 128 && ny < 40) level[ny * 128 + nx] += error;
                }
            }
        }
        return pixels;
    }

    function check(file) {
        if (!["image/png", "image/jpeg", "image/webp", "image/bmp", "image/gif"].includes(file.type)) {
            throw new Error("Choose a PNG, JPEG, WebP, BMP or GIF image.");
        }
        if (file.size > 10 * 1024 * 1024) throw new Error("Image must be smaller than 10 MB.");
    }

    async function still(file) {
        const image = await createImageBitmap(file);
        try {
            if (!image.width || !image.height || image.width * image.height > 20_000_000) {
                throw new Error("Image is too large (maximum 20 megapixels).");
            }
            return toGrey([fit(image, image.width, image.height)]);
        } finally {
            image.close();
        }
    }

    /* GG's limit for an animation, and its pace: one picture every 100 ms whatever the GIF's own delays. */
    const MAX_FRAMES = 600;
    const STEP_MS = 100;

    /* A file as grey levels, before it becomes pixels (convert): one picture, or every frame of an animated GIF
       decoded whole, as the browser composes it. */
    async function load(file) {
        check(file);
        if (file.type !== "image/gif" || typeof ImageDecoder === "undefined") return still(file);
        const decoder = new ImageDecoder({data: await file.arrayBuffer(), type: "image/gif"});
        try {
            await decoder.tracks.ready;
            const count = decoder.tracks.selectedTrack?.frameCount ?? 1;
            if (count <= 1) return still(file);
            if (count > MAX_FRAMES) throw new Error(`An animation can have up to ${MAX_FRAMES} frames; this one has ${count}.`);
            const frames = [];
            for (let index = 0; index < count; index++) {
                const {image} = await decoder.decode({frameIndex: index});
                try {
                    frames.push(fit(image, image.displayWidth, image.displayHeight));
                } finally {
                    image.close();
                }
            }
            return toGrey(frames);
        } finally {
            decoder.close();
        }
    }

    /* Pixels to the hex of one 640-byte picture (row by row, the first pixel in the high bit), and back. */
    function pack(pixels) {
        let text = "";
        for (let byte = 0; byte < 640; byte++) {
            let value = 0;
            for (let bit = 0; bit < 8; bit++) if (pixels[byte * 8 + bit]) value |= 0x80 >> bit;
            text += value.toString(16).padStart(2, "0");
        }
        return text;
    }

    function unpack(text) {
        const pixels = new Array(128 * 40).fill(false);
        for (let byte = 0; byte < 640; byte++) {
            const value = parseInt(text.slice(byte * 2, byte * 2 + 2), 16);
            for (let bit = 0; bit < 8; bit++) pixels[byte * 8 + bit] = (value & (0x80 >> bit)) !== 0;
        }
        return pixels;
    }

    return {load, convert, pack, unpack, logo, STEP_MS};
})();
