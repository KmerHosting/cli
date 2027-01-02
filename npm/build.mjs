// Writes the npm packages of one release: node npm/build.mjs VERSION ARCHIVES_DIR OUT_DIR
// ARCHIVES_DIR holds the archives of the GitHub release, already unpacked. OUT_DIR must not exist.
import { chmodSync, copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const [version, archives, out] = process.argv.slice(2);
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version ?? "") || !archives || !out) {
  console.error("Usage: node npm/build.mjs VERSION ARCHIVES_DIR OUT_DIR");
  process.exit(1);
}

const here = dirname(fileURLToPath(import.meta.url));
const systems = [
  ["linux", "x64", "x86_64-unknown-linux-musl", "Linux x86_64"],
  ["linux", "arm64", "aarch64-unknown-linux-musl", "Linux arm64"],
  ["darwin", "arm64", "aarch64-apple-darwin", "macOS Apple silicon"],
  ["darwin", "x64", "x86_64-apple-darwin", "macOS Intel"],
  ["win32", "x64", "x86_64-pc-windows-msvc", "Windows x86_64"],
];
const shared = {
  version,
  license: "Apache-2.0",
  homepage: "https://kmerhosting.com/docs/developer/cli",
  repository: { type: "git", url: "git+https://github.com/KmerHosting/cli.git" },
  bugs: "https://github.com/KmerHosting/cli/issues",
  publishConfig: { access: "public" },
};

function write(folder, manifest, readme) {
  writeFileSync(join(folder, "package.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  writeFileSync(join(folder, "README.md"), readme);
  copyFileSync(join(here, "..", "LICENSE"), join(folder, "LICENSE"));
}

const optionalDependencies = {};
for (const [os, cpu, target, label] of systems) {
  const name = `@kmerhosting/cli-${os}-${cpu}`;
  const program = `kmerhosting${os === "win32" ? ".exe" : ""}`;
  const folder = join(out, `cli-${os}-${cpu}`);
  mkdirSync(join(folder, "bin"), { recursive: true });
  copyFileSync(join(archives, `kmerhosting-cli-${target}`, program), join(folder, "bin", program));
  chmodSync(join(folder, "bin", program), 0o755);
  write(
    folder,
    { name, description: `The kmerhosting program for ${label}. Install @kmerhosting/cli instead.`, ...shared, os: [os], cpu: [cpu], files: ["bin"] },
    `# ${name}\n\nThe \`kmerhosting\` program for ${label}. Install [@kmerhosting/cli](https://www.npmjs.com/package/@kmerhosting/cli): it picks the right package for your system.\n`,
  );
  optionalDependencies[name] = version;
}

const main = join(out, "cli");
mkdirSync(join(main, "bin"), { recursive: true });
copyFileSync(join(here, "kmerhosting.js"), join(main, "bin", "kmerhosting.js"));
chmodSync(join(main, "bin", "kmerhosting.js"), 0o755);
write(
  main,
  {
    name: "@kmerhosting/cli",
    description: "Official command-line interface for KmerHosting: domains, DNS, email, hosting, VPS, billing and support.",
    keywords: ["kmerhosting", "cli", "hosting", "vps", "domains", "dns"],
    ...shared,
    bin: { kmerhosting: "bin/kmerhosting.js" },
    files: ["bin"],
    engines: { node: ">=18" },
    optionalDependencies,
  },
  readFileSync(join(here, "README.md"), "utf8"),
);
