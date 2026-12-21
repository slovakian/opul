#!/usr/bin/env node
import { readFileSync, writeFileSync } from "node:fs";
import { parseArgs } from "node:util";

const SEMVER_REGEX =
  /^v?(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)(?:-(?:(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*)(?:\.(?:0|[1-9]\d*|\d*[a-zA-Z-][0-9a-zA-Z-]*))*))?(?:\+(?:[0-9a-zA-Z-]+(?:\.[0-9a-zA-Z-]+)*))?$/u;

const DEFAULT_REPO = process.env.GITHUB_REPOSITORY || "slovakian/opul";

const PLACEHOLDER_PUBKEY =
  "RWT8iRVV0REtfQVx6fR88brgQ352XvdZFwPAXLDXioHhoBFcM6QbHd1M";

const printUsage = () => {
  console.log(`Usage: Scripts/generate-rune-updater-manifest.mjs [OPTIONS]

Options:
  --version <semver>        App version
  --channel <channel>       stable or nightly (default: stable)
  --tag <tag>               Release tag
  --repo <owner/repo>       GitHub repository
  --arm64-url <url>         darwin-aarch64 archive URL
  --arm64-sig <sig_or_file> darwin-aarch64 minisign signature
  --x64-url <url>           darwin-x86_64 archive URL
  --x64-sig <sig_or_file>   darwin-x86_64 minisign signature
  --output, -o <file>       Output JSON path
  --validate <file>         Validate an existing Rune updater manifest
  --help, -h                Show this help message`);
};

const resolveSignature = (value) => {
  if (!value) {
    return "";
  }

  try {
    return readFileSync(value, "utf-8").trim();
  } catch {
    return String(value).trim();
  }
};

const validateManifest = (manifest) => {
  if (!manifest) {
    throw new Error("Manifest must be non-empty");
  }

  if (!manifest.version || !SEMVER_REGEX.test(manifest.version)) {
    throw new Error(`Invalid version: ${manifest.version}`);
  }

  if (!manifest.platforms) {
    throw new Error("Manifest platforms are required");
  }

  for (const key of ["darwin-aarch64", "darwin-x86_64"]) {
    const asset = manifest.platforms[key];

    if (!asset?.url || !asset?.signature) {
      throw new Error(`Missing ${key} url or signature`);
    }

    if (!String(asset.signature).includes("untrusted comment:")) {
      throw new Error(`${key} signature is not a minisign signature`);
    }
  }

  return true;
};

const runValidationMode = (filePath) => {
  const raw = readFileSync(filePath, "utf-8");
  const parsed = JSON.parse(raw);

  validateManifest(parsed);
  console.log(`Validated ${filePath}`);
};

const buildManifest = (values) => {
  const rawVersion = values.version ?? "";

  const normalizedVersion = rawVersion.startsWith("v")
    ? rawVersion.slice(1)
    : rawVersion;

  if (!normalizedVersion || !SEMVER_REGEX.test(normalizedVersion)) {
    throw new Error("A valid --version is required");
  }

  const channel = values.channel === "nightly" ? "nightly" : "stable";

  const defaultTag =
    channel === "nightly" ? "nightly" : `v${normalizedVersion}`;

  const tag = values.tag || defaultTag;
  const repo = values.repo || DEFAULT_REPO;
  const prefix = channel === "nightly" ? "Opul-Rune-Nightly" : "Opul-Rune";

  const arm64Sig = resolveSignature(values["arm64-sig"]);
  const x64Sig = resolveSignature(values["x64-sig"]);

  const manifest = {
    platforms: {
      "darwin-aarch64": {
        signature: arm64Sig,
        url:
          values["arm64-url"] ||
          `https://github.com/${repo}/releases/download/${tag}/${prefix}-arm64.app.tar.gz`,
      },
      "darwin-x86_64": {
        signature: x64Sig,
        url:
          values["x64-url"] ||
          `https://github.com/${repo}/releases/download/${tag}/${prefix}-x64.app.tar.gz`,
      },
    },
    version: normalizedVersion,
  };

  validateManifest(manifest);

  return manifest;
};

const main = () => {
  const { values } = parseArgs({
    allowPositionals: false,
    options: {
      "arm64-sig": { type: "string" },
      "arm64-url": { type: "string" },
      channel: { default: "stable", type: "string" },
      help: { short: "h", type: "boolean" },
      output: { short: "o", type: "string" },
      repo: { default: DEFAULT_REPO, type: "string" },
      tag: { type: "string" },
      validate: { type: "string" },
      version: { type: "string" },
      "x64-sig": { type: "string" },
      "x64-url": { type: "string" },
    },
  });

  if (values.help) {
    printUsage();
    process.exit(0);
  }

  if (values.validate) {
    runValidationMode(values.validate);

    return;
  }

  if (!values.version) {
    throw new Error("A valid --version is required");
  }

  if (
    PLACEHOLDER_PUBKEY &&
    process.env.OPUL_RUNE_UPDATE_PUBKEY === PLACEHOLDER_PUBKEY
  ) {
    console.error(
      "Refusing to advertise updates against the development placeholder public key."
    );
    process.exit(1);
  }

  const manifest = buildManifest(values);
  const jsonStr = `${JSON.stringify(manifest, null, 2)}\n`;
  const channel = values.channel === "nightly" ? "nightly" : "stable";

  const defaultOutput =
    channel === "nightly" ? "rune-nightly.json" : "rune-latest.json";

  const outputPath = values.output ?? defaultOutput;

  writeFileSync(outputPath, jsonStr, "utf-8");
  console.log(`Wrote ${outputPath}`);
};

main();
