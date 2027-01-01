import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
// @ts-expect-error a script without types
import { check, checkSignature, makeList, notesOf, readKey, versions, withVersion } from "./release.mjs";

const disk = (path: string) => readFileSync(path, "utf8");
const b64 = (text: string | Buffer) => Buffer.from(text).toString("base64");

/** A key and its signatures, written as `tauri signer` does. */
function signer(id = "12345678") {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = Buffer.from(publicKey.export({ format: "jwk" }).x!, "base64url");
  return {
    pubkey: b64(`untrusted comment: minisign public key\n${b64(Buffer.concat([Buffer.from(`Ed${id}`), raw]))}\n`),
    sign: (file: string, version: string) => {
      const made = sign(null, createHash("blake2b512").update(file).digest(), privateKey);
      const comment = `timestamp:1\tfile:x\tversion:${version}`;
      const global = sign(null, Buffer.concat([made, Buffer.from(comment)]), privateKey);
      return b64(`untrusted comment: signature\n${b64(Buffer.concat([Buffer.from(`ED${id}`), made]))}\ntrusted comment: ${comment}\n${b64(global)}\n`);
    },
  };
}
const ours = signer();
const NAMES = ["AgentFlow_1.0.0_amd64.AppImage", "AgentFlow_1.0.0_amd64.deb", "AgentFlow_1.0.0_x64-setup.exe", "AgentFlow.app.tar.gz"];
const folder = (change: Record<string, string> = {}) => {
  const files: Record<string, string> = Object.fromEntries(NAMES.flatMap((n) => [[n, n], [`${n}.sig`, ours.sign(n, "1.0.0")]]));
  Object.assign(files, change);
  return { files: Object.keys(files), read: (n: string) => Buffer.from(files[n]), pubkey: ours.pubkey, tag: "v1.0.0", notes: "New", date: "2027-01-01T00:00:00Z" };
};

describe("a release", () => {
  it("has the same version everywhere, and can change it", () => {
    expect(new Set(Object.values(versions(disk))).size).toBe(1);
    const next = withVersion(disk, "9.8.7-beta.6");
    expect(new Set(Object.values(versions((path: string) => next[path])))).toEqual(new Set(["9.8.7-beta.6"]));
    // Nothing but the version
    for (const [path, text] of Object.entries<string>(next)) expect(text.split("\n").length).toBe(disk(path).split("\n").length);
  });

  it("is refused with another version, no changelog or no key", () => {
    const { problems } = check((path: string) => (path === "CHANGELOG.md" ? "## [0.0.1]\n" : disk(path).replace(/"pubkey": ".*"/, '"pubkey": ""')), "v9.9.9");
    expect(problems.join("\n")).toMatch(/package\.json says .*not 9\.9\.9[^]*CHANGELOG\.md says nothing[^]*no public key/);
    expect(check(disk, "1.0").problems[0]).toContain("should look like");
  });

  it("takes its notes from the changelog", () => {
    expect(notesOf("# Changelog\n\n## [2.0.0] - 2027\n\n### Added\n- A\n\n## [1.0.0]\n- B\n", "2.0.0")).toBe("### Added\n- A");
    expect(notesOf("## [2.0.0-beta.1]\n- A\n", "2.0.0")).toBeNull();
  });

  it("does not take for a key what only looks like one", () => {
    for (const key of ["", "  ", "TODO", b64("untrusted comment: x\nAAAA\n")]) expect(() => readKey(key)).toThrow();
  });

  it("lists the packages by what installed the app", () => {
    const list = makeList(folder());
    expect(Object.keys(list.platforms)).toEqual(["linux-x86_64-appimage", "linux-x86_64-deb", "windows-x86_64-nsis", "darwin-aarch64-app"]);
    expect(list.platforms["linux-x86_64-deb"].url).toBe("https://github.com/Mrjojono/agent-flow/releases/download/v1.0.0/AgentFlow_1.0.0_amd64.deb");
  });

  it("is refused if a package is missing, changed, or signed by another key or for another version", () => {
    const name = NAMES[0];
    expect(() => makeList({ ...folder(), files: [] })).toThrow("0 found");
    expect(() => makeList(folder({ [name]: "changed" }))).toThrow("does not match");
    expect(() => makeList(folder({ [`${name}.sig`]: signer("87654321").sign(name, "1.0.0") }))).toThrow("another key");
    // The same identifier, but not the same key
    expect(() => makeList(folder({ [`${name}.sig`]: signer().sign(name, "1.0.0") }))).toThrow("does not match");
    expect(() => makeList(folder({ [`${name}.sig`]: ours.sign(name, "0.9.0") }))).toThrow("not signed for version 1.0.0");
  });

  it("does not trust a comment changed after the signature", () => {
    const text = Buffer.from(ours.sign("x", "0.9.0"), "base64").toString().replace("version:0.9.0", "version:1.0.0");
    expect(() => checkSignature(Buffer.from("x"), b64(text), readKey(ours.pubkey), "1.0.0")).toThrow("comment of the signature");
  });
});
