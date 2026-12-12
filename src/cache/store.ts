import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { IR_VERSION, type GraphContribution } from "../ir/types.js";

export class ExtractionCache {
  private readonly dir: string;

  constructor(cacheDir = ".beetle-cache") {
    this.dir = path.resolve(cacheDir, "extract");
  }

  computeKey(
    contentHash: string,
    extractorName: string,
    extractorVersion: string,
    configHash: string,
  ): string {
    return crypto
      .createHash("sha256")
      .update(`${IR_VERSION}:${contentHash}:${extractorName}:${extractorVersion}:${configHash}`)
      .digest("hex");
  }

  get(key: string): GraphContribution[] | null {
    const file = path.join(this.dir, `${key.slice(0, 2)}`, `${key}.json`);
    if (!fs.existsSync(file)) return null;
    try {
      const raw = fs.readFileSync(file, "utf8");
      const parsed = JSON.parse(raw) as { irVersion?: string; contributions?: GraphContribution[] };
      if (parsed.irVersion !== IR_VERSION || !Array.isArray(parsed.contributions)) {
        return null;
      }
      return parsed.contributions;
    } catch {
      // Cache corruption must trigger recomputation, never a scan failure
      return null;
    }
  }

  set(key: string, contributions: GraphContribution[]): void {
    try {
      const sub = path.join(this.dir, key.slice(0, 2));
      fs.mkdirSync(sub, { recursive: true });
      const file = path.join(sub, `${key}.json`);
      fs.writeFileSync(
        file,
        JSON.stringify({ irVersion: IR_VERSION, contributions }),
        "utf8",
      );
    } catch {
      // Best-effort cache write
    }
  }
}
