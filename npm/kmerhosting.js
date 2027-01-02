#!/usr/bin/env node
"use strict";
// Starts the `kmerhosting` program of this system. npm installs only the package that fits
// (see optionalDependencies), so nothing is downloaded or run at install time.
const { spawnSync } = require("node:child_process");

const systems = {
  "linux x64": "linux-x64",
  "linux arm64": "linux-arm64",
  "darwin arm64": "darwin-arm64",
  "darwin x64": "darwin-x64",
  "win32 x64": "win32-x64",
};

function fail(message) {
  console.error(`Error: ${message}`);
  process.exit(1);
}

const system = systems[`${process.platform} ${process.arch}`];
if (!system) {
  fail(
    `The npm package has no program for ${process.platform} ${process.arch}. Other ways to install: https://kmerhosting.com/docs/developer/cli`,
  );
}

const name = `@kmerhosting/cli-${system}`;
let program;
try {
  program = require.resolve(`${name}/bin/kmerhosting${process.platform === "win32" ? ".exe" : ""}`);
} catch {
  fail(`${name} is missing. Install again without --omit=optional: npm install -g @kmerhosting/cli`);
}

const result = spawnSync(program, process.argv.slice(2), { stdio: "inherit" });
if (result.error) fail(`${program} could not start: ${result.error.message}`);
if (result.signal) process.kill(process.pid, result.signal);
else process.exitCode = result.status;
