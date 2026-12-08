const {test} = require("node:test");
const assert = require("node:assert/strict");
const {loadFrontend} = require("./helpers.cjs");

function imageTools(overrides = {}) {
    return loadFrontend("oled/image.js", overrides, "OledImage");
}

/* A canvas whose picture is `data` (128 × 40 RGBA); `placement` gets where the image was drawn. */
function canvasWith(data, record = () => {}) {
    return {
        createElement: () => ({
            getContext: () => ({
                fillRect() {},
                drawImage: (_image, ...rect) => record(rect),
                getImageData: () => ({data}),
            }),
        }),
    };
}

test("OLED conversion gives exactly 128 × 40 pixels and keeps black and white at every contrast", () => {
    const image = imageTools();
    const grey = new Float32Array(128 * 40);
    grey[0] = 255;
    grey[1] = 0;
    grey[2] = 200;
    grey[3] = 60;
    for (const contrast of [-20, 0, 100]) {
        const pixels = image.convert(grey, {dither: false, contrast});
        assert.equal(pixels.length, 5120);
        assert.equal(pixels[0], true, "white stays lit");
        assert.equal(pixels[1], false, "black stays dark");
    }
    // A black picture stays black with dithering on: no stray dots on the background.
    assert.ok(image.convert(new Float32Array(5120), {dither: true, contrast: 100}).every((lit) => !lit));
    const packed = image.pack(image.convert(grey, {dither: false}));
    assert.equal(packed.length, 1280, "one picture is 640 bytes");
    assert.deepEqual(image.unpack(packed), image.convert(grey, {dither: false}));
});

test("a saturated colour on a black background stays visible", async () => {
    const data = new Uint8ClampedArray(128 * 40 * 4);
    // Pure red and pure blue inside the picture; GG's plain luminance would make them 54 and 18 of 255.
    data.set([255, 0, 0, 255], (20 * 128 + 60) * 4);
    data.set([0, 0, 255, 255], (20 * 128 + 61) * 4);
    const image = imageTools({
        createImageBitmap: async () => ({width: 100, height: 100, close() {}}),
        document: canvasWith(data),
    });
    const [grey] = await image.load({type: "image/png", size: 100});
    const pixels = image.convert(grey, {dither: false});
    assert.equal(pixels[20 * 128 + 60], true);
    assert.equal(pixels[20 * 128 + 61], true);
});

test("image import fits and centres the image, closes the bitmap, and rejects unsafe files", async () => {
    let decoded = 0;
    let closed = 0;
    let placement;
    const image = imageTools({
        createImageBitmap: async () => {
            decoded++;
            return {width: 100, height: 100, close() { closed++; }};
        },
        document: canvasWith(new Uint8ClampedArray(128 * 40 * 4), (rect) => { placement = rect; }),
    });
    await assert.rejects(image.load({type: "image/svg+xml", size: 100}), /Choose a/);
    await assert.rejects(image.load({type: "image/png", size: 11 * 1024 * 1024}), /10 MB/);
    assert.equal(decoded, 0);
    const frames = await image.load({type: "image/png", size: 100});
    assert.deepEqual(placement, [44, 0, 40, 40]);
    assert.equal(frames.length, 1, "a still image is one frame");
    assert.equal(frames[0].length, 5120);
    assert.equal(closed, 1);
});

test("an oversized image is refused and its bitmap still closed", async () => {
    let closed = 0;
    const image = imageTools({
        createImageBitmap: async () => ({width: 10_000, height: 10_000, close() { closed++; }}),
        document: canvasWith(new Uint8ClampedArray(128 * 40 * 4)),
    });
    await assert.rejects(image.load({type: "image/png", size: 100}), /20 megapixels/);
    assert.equal(closed, 1);
});
