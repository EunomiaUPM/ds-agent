#!/usr/bin/env node
import { existsSync, mkdtempSync, readdirSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const __dirname = dirname(fileURLToPath(import.meta.url));
const guiRoot = resolve(__dirname, "..");
const sharedSrc = resolve(guiRoot, "shared/src");
const adminSrc = resolve(guiRoot, "admin/src");
const testsDir = resolve(sharedSrc, "__tests__");

const aliasPlugin = {
  name: "gui-workspace-aliases",
  setup(b) {
    b.onResolve({ filter: /^shared\/src\// }, (args) => ({
      path: resolve(sharedSrc, args.path.slice("shared/src/".length)),
    }));
    b.onResolve({ filter: /^shared\// }, (args) => ({
      path: resolve(sharedSrc, args.path.slice("shared/".length)),
    }));
    b.onResolve({ filter: /^@\// }, (args) => ({
      path: resolve(adminSrc, args.path.slice(2)),
    }));
  },
};

function resolveWithExtensions(basePath) {
  for (const suffix of ["", ".ts", ".tsx", ".js", ".jsx", "/index.ts", "/index.tsx"]) {
    const candidate = `${basePath}${suffix}`;
    if (existsSync(candidate) && statSync(candidate).isFile()) {
      return candidate;
    }
  }
  return basePath;
}

const resolvedAliasPlugin = {
  name: "gui-workspace-aliases-ext",
  setup(b) {
    b.onResolve({ filter: /^(shared\/|@\/)/ }, (args) => {
      let target;
      if (args.path.startsWith("shared/src/")) {
        target = resolve(sharedSrc, args.path.slice("shared/src/".length));
      } else if (args.path.startsWith("shared/")) {
        target = resolve(sharedSrc, args.path.slice("shared/".length));
      } else {
        target = resolve(adminSrc, args.path.slice(2));
      }
      return { path: resolveWithExtensions(target) };
    });
  },
};

const viteWorkerPlugin = {
  name: "vite-worker-stub",
  setup(b) {
    b.onResolve({ filter: /\?worker$/ }, (args) => ({
      path: args.path,
      namespace: "vite-worker",
    }));
    b.onLoad({ filter: /.*/, namespace: "vite-worker" }, () => ({
      contents: "export default class MockWorker { postMessage() {} terminate() {} }",
      loader: "js",
    }));
  },
};

const testEntries = readdirSync(testsDir)
  .filter((f) => /\.test\.tsx?$/.test(f))
  .sort()
  .map((f) => join(testsDir, f));

if (testEntries.length === 0) {
  console.error("No GUI unit tests found in", testsDir);
  process.exit(1);
}

const outDir = mkdtempSync(join(tmpdir(), "eunomia-gui-tests-"));
try {
  const outFiles = [];
  for (const entry of testEntries) {
    const outFile = join(outDir, basename(entry).replace(/\.tsx?$/, ".cjs"));
    await build({
      entryPoints: [entry],
      outfile: outFile,
      bundle: true,
      platform: "node",
      format: "cjs",
      target: "node20",
      jsx: "automatic",
      tsconfig: resolve(guiRoot, "admin/tsconfig.json"),
      sourcemap: "inline",
      absWorkingDir: guiRoot,
      nodePaths: [join(guiRoot, "node_modules")],
      plugins: [viteWorkerPlugin, resolvedAliasPlugin, aliasPlugin],
      external: ["node:*"],
      loader: { ".css": "empty" },
      define: {
        "import.meta.env.PROD": "false",
        "import.meta.env.DEV": "true",
      },
    });
    outFiles.push(outFile);
  }

  const run = spawnSync(process.execPath, ["--test", ...outFiles], {
    cwd: guiRoot,
    stdio: "inherit",
  });
  process.exitCode = run.status ?? 1;
} finally {
  rmSync(outDir, { recursive: true, force: true });
}
