#!/usr/bin/env node
// What a release must respect, and the list that the app reads to find it.
//
//   node scripts/release.mjs set 1.2.3             writes the version everywhere
//   node scripts/release.mjs check [v1.2.3]        versions, changelog and public key
//   node scripts/release.mjs list <folder> v1.2.3  checks each signature, writes latest.json and notes.md there
import { createHash, createPublicKey, verify } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const REPO = "https://github.com/Mrjojono/agent-flow";

const VERSION = /^\d+\.\d+\.\d+(-(alpha|beta|rc)\.\d+)?$/;

/** The installer that made a copy of the app says which of these it takes. */
const PACKAGES = [
  ["linux-x86_64-appimage", /_amd64\.AppImage$/],
  ["linux-x86_64-deb", /_amd64\.deb$/],
  ["windows-x86_64-nsis", /_x64-setup\.exe$/],
  ["darwin-aarch64-app", /\.app\.tar\.gz$/],
];

/** Every place that says the version, with what it says. */
export function versions(read) {
  const cargo = (text, name) => text.match(new RegExp(`name = "${name}"\\s+version = "([^"]+)"`))?.[1];
  const json = (path) => JSON.parse(read(path));
  const lock = json("package-lock.json");
  return {
    "package.json": json("package.json").version,
    "package-lock.json": lock.version === lock.packages[""].version ? lock.version : `${lock.version} and ${lock.packages[""].version}`,
    "src-tauri/tauri.conf.json": json("src-tauri/tauri.conf.json").version,
    "src-tauri/Cargo.toml": cargo(read("src-tauri/Cargo.toml"), "agent-flow"),
    "src-tauri/core/Cargo.toml": cargo(read("src-tauri/core/Cargo.toml"), "agentflow-core"),
    "src-tauri/Cargo.lock (agent-flow)": cargo(read("src-tauri/Cargo.lock"), "agent-flow"),
    "src-tauri/Cargo.lock (agentflow-core)": cargo(read("src-tauri/Cargo.lock"), "agentflow-core"),
  };
}

const json = (text, version) => text.replace(/"version": "[^"]+"/, `"version": "${version}"`);
const cargo = (text, version) =>
  text.replace(/(name = "(?:agent-flow|agentflow-core)"\s+version = )"[^"]+"/g, `$1"${version}"`);

/** The files of `versions` with another version. */
export const withVersion = (read, version) => ({
  "package.json": json(read("package.json"), version),
  // Twice at its top: for the file, then for the package
  "package-lock.json": json(read("package-lock.json"), version).replace(/("packages": \{\s+"": \{[^}]*?)"version": "[^"]+"/, `$1"version": "${version}"`),
  "src-tauri/tauri.conf.json": json(read("src-tauri/tauri.conf.json"), version),
  "src-tauri/Cargo.toml": cargo(read("src-tauri/Cargo.toml"), version),
  "src-tauri/core/Cargo.toml": cargo(read("src-tauri/core/Cargo.toml"), version),
  "src-tauri/Cargo.lock": cargo(read("src-tauri/Cargo.lock"), version),
});

/** What the changelog says of a version, without its title. */
export function notesOf(changelog, version) {
  const parts = changelog.split(/^## /m).slice(1);
  const part = parts.find((p) => p.startsWith(`[${version}]`));
  return part?.slice(part.indexOf("\n") + 1).trim() || null;
}

const lines = (base64) => Buffer.from(base64, "base64").toString("utf8").split("\n");

/** The public key of `tauri signer generate`, or why it is not one. */
export function readKey(pubkey) {
  if (!pubkey?.trim()) throw new Error("no public key in src-tauri/tauri.conf.json (plugins.updater.pubkey): see docs/RELEASING.md");
  const bytes = Buffer.from(lines(pubkey)[1] ?? "", "base64");
  if (bytes.length !== 42 || bytes.toString("latin1", 0, 2) !== "Ed") throw new Error("plugins.updater.pubkey is not a key made by `tauri signer generate`");
  const key = createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: bytes.subarray(10).toString("base64url") }, format: "jwk" });
  return { id: bytes.subarray(2, 10), key };
}

/** Throws unless the app would accept this file as this version. */
export function checkSignature(file, signature, { id, key }, version) {
  const [, main, trusted, global] = lines(signature);
  const bytes = Buffer.from(main ?? "", "base64");
  if (bytes.length !== 74 || bytes.toString("latin1", 0, 2) !== "ED") throw new Error("the signature cannot be read");
  if (!bytes.subarray(2, 10).equals(id)) throw new Error("signed with another key than the one in tauri.conf.json");
  const made = bytes.subarray(10);
  if (!verify(null, createHash("blake2b512").update(file).digest(), key, made)) throw new Error("the signature does not match the file");
  const comment = (trusted ?? "").replace(/^trusted comment: /, "");
  if (!verify(null, Buffer.concat([made, Buffer.from(comment)]), key, Buffer.from(global ?? "", "base64"))) throw new Error("the comment of the signature was changed");
  if (!comment.split("\t").includes(`version:${version}`)) throw new Error(`not signed for version ${version}: "${comment}"`);
}

export function check(read, tag) {
  const problems = [];
  const found = versions(read);
  const version = tag ? tag.replace(/^v/, "") : found["package.json"];
  if (tag && !(tag.startsWith("v") && VERSION.test(version))) problems.push(`the tag ${tag} should look like v1.2.3 or v1.2.3-beta.1`);
  for (const [place, said] of Object.entries(found)) if (said !== version) problems.push(`${place} says ${said}, not ${version}`);
  if (!notesOf(read("CHANGELOG.md"), version)) problems.push(`CHANGELOG.md says nothing of ${version}`);
  try {
    readKey(JSON.parse(read("src-tauri/tauri.conf.json")).plugins?.updater?.pubkey);
  } catch (e) {
    problems.push(e.message);
  }
  return { version, problems };
}

/** What the app reads: all the packages, or an error. */
export function makeList({ files, read, pubkey, tag, notes, date }) {
  const version = tag.replace(/^v/, "");
  const key = readKey(pubkey);
  const platforms = {};
  for (const [platform, name] of PACKAGES) {
    const found = files.filter((f) => name.test(f));
    if (found.length !== 1) throw new Error(`${platform}: one package expected, ${found.length} found`);
    const signature = read(`${found[0]}.sig`).toString("utf8").trim();
    try {
      checkSignature(read(found[0]), signature, key, version);
    } catch (e) {
      throw new Error(`${basename(found[0])}: ${e.message}`);
    }
    platforms[platform] = { signature, url: `${REPO}/releases/download/${tag}/${encodeURIComponent(basename(found[0]))}` };
  }
  return { version, notes, pub_date: date, platforms };
}

function main([command, ...args]) {
  const read = (path) => readFileSync(join(ROOT, path), "utf8");
  if (command === "set" && VERSION.test(args[0])) {
    for (const [path, text] of Object.entries(withVersion(read, args[0]))) writeFileSync(join(ROOT, path), text);
    console.log(`Version ${args[0]} is written. Say what it changes in CHANGELOG.md.`);
  } else if (command === "check") {
    const { version, problems } = check(read, args[0]);
    if (problems.length) throw new Error(problems.join("\n"));
    console.log(`Version ${version} is ready.`);
  } else if (command === "list" && args.length === 2) {
    const [folder, tag] = args;
    const notes = notesOf(read("CHANGELOG.md"), tag.replace(/^v/, ""));
    if (!notes) throw new Error(`CHANGELOG.md says nothing of ${tag}`);
    const list = makeList({
      files: readdirSync(folder),
      read: (name) => readFileSync(join(folder, name)),
      pubkey: JSON.parse(read("src-tauri/tauri.conf.json")).plugins?.updater?.pubkey,
      tag,
      notes,
      date: new Date().toISOString(),
    });
    writeFileSync(join(folder, "latest.json"), JSON.stringify(list, null, 2));
    writeFileSync(join(folder, "notes.md"), `${notes}\n`);
    console.log(`${Object.keys(list.platforms).length} packages signed for ${tag}.`);
  } else {
    throw new Error("usage: release.mjs set <version> | check [tag] | list <folder> <tag>");
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    main(process.argv.slice(2));
  } catch (e) {
    console.error(e.message);
    process.exitCode = 1;
  }
}
