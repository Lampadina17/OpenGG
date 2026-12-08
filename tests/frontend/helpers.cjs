const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

// Each load gets its own globals; mocks never leak between tests.
function loadFrontend(file, globals = {}, expression) {
    const filename = path.join(__dirname, "../../src-tauri/frontend", file);
    const context = vm.createContext(globals);
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, {filename});
    return expression ? vm.runInContext(expression, context) : context;
}

module.exports = {loadFrontend};
