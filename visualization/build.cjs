const { readFileSync, writeFileSync } = require("node:fs");
const { stripTypeScriptTypes } = require("node:module");
const { join } = require("node:path");

const source = readFileSync(join(__dirname, "lab.ts"), "utf8");
const javascript = stripTypeScriptTypes(source, {mode: "strip"})
  .split("\n").map(line => line.trimEnd()).join("\n").trim();
writeFileSync(join(__dirname, "..", "docs", "lab.js"), javascript + "\n");
