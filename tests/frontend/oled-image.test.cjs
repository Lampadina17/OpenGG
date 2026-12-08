const {test} = require("node:test");
const assert = require("node:assert/strict");
const {loadFrontend} = require("./helpers.cjs");

function imageTools(overrides = {}) {
    return loadFrontend("oled/image.js", overrides, "OledImage");
}

test("OLED conversion uses luminance and alpha, with exactly 128 × 40 pixels", () => {
    const image = imageTools();
    const data = new Uint8ClampedArray(128 * 40 * 4);
    data.set([255, 255, 255, 255], 0);
    data.set([255, 255, 255, 0], 4);
    data.set([0, 255, 0, 255], 8);
    data.set([255, 0, 0, 255], 12);
    const pixels = image.monochrome(data);
    assert.equal(pixels.length, 5120);
    assert.deepEqual(Array.from(pixels.slice(0, 4)), [true, false, true, false]);
    assert.throws(() => image.monochrome(new Uint8Array(4)), /dimensions/);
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
        document: {
            createElement: () => ({
                getContext: () => ({
                    fillRect() {},
                    drawImage: (_image, ...rect) => { placement = rect; },
                    getImageData: () => ({data: new Uint8ClampedArray(128 * 40 * 4)}),
                }),
            }),
        },
    });
    await assert.rejects(image.load({type: "image/svg+xml", size: 100}), /Choose a/);
    await assert.rejects(image.load({type: "image/png", size: 11 * 1024 * 1024}), /10 MB/);
    assert.equal(decoded, 0);
    const pixels = await image.load({type: "image/png", size: 100});
    assert.deepEqual(placement, [44, 0, 40, 40]);
    assert.equal(pixels.length, 5120);
    assert.equal(closed, 1);
});
