// `npm run tauri …` desde la raíz: lanza la CLI de Tauri y, tras un `build`, deja el ejecutable en `bin`.
// Antes de compilar hay que cerrar K-Lab: con el exe abierto falla la copia a `bin`.
import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const cli = createRequire(join(root, "ui", "package.json")).resolve("@tauri-apps/cli/tauri.js");
const args = process.argv.slice(2);
const { status } = spawnSync(process.execPath, [cli, ...args], { stdio: "inherit", cwd: join(root, "app") });
if (status !== 0) process.exit(status ?? 1);
if (args[0] === "build") {
  const profile = args.includes("--debug") ? "debug" : "release";
  mkdirSync(join(root, "bin"), { recursive: true });
  copyFileSync(join(root, "target", profile, "K-Lab.exe"), join(root, "bin", "K-Lab.exe"));
  console.log("Copiado a bin/K-Lab.exe");
}
