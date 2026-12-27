// Sends the experiment's requests through Claude Code (`claude -p`), on the
// plan it is signed in with, instead of the paid API. Claude Code has no custom
// tools here, so the edit tool's input is asked for as structured output, and a
// retry repeats the conversation as text.

import { execFile, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Without API keys, other endpoints or the settings of a surrounding session,
// Claude Code uses its own sign-in.
export const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !/^(ANTHROPIC|CLAUDE|AWS_|GOOGLE_)/.test(k)));

/** Throws unless Claude Code is signed in with a claude.ai plan. */
export function checkPlan() {
  const status = JSON.parse(execFileSync("claude", ["auth", "status"], { env, encoding: "utf8" }));
  if (!status.loggedIn || status.authMethod !== "claude.ai" || !status.subscriptionType) {
    throw new Error("Claude Code is not signed in with a claude.ai plan, so calls could be billed.");
  }
  return status.subscriptionType;
}

function words(content) {
  if (typeof content === "string") return content;
  return content.map((b) => {
    if (b.type === "tool_use") return `You tried these edits:\n${JSON.stringify(b.input)}`;
    if (b.type === "tool_result") return `They failed:\n${b.content}\n\nGive a complete new list of edits.`;
    return "";
  }).join("\n");
}

/** The arguments and prompt for one request. */
export function commandFor(params) {
  const tool = params.tools?.[0];
  const system = tool ? `${params.system}\n\nYou call ${tool.name} by giving its input as your answer. ${tool.description}` : params.system;
  return {
    prompt: params.messages.map((m) => words(m.content)).join("\n\n"),
    args: ["-p", "--model", params.model, "--effort", params.output_config.effort, "--system-prompt", system,
      "--json-schema", JSON.stringify(tool ? tool.input_schema : params.output_config.format.schema),
      "--output-format", "json", "--tools", "", "--setting-sources", "", "--strict-mcp-config",
      "--disable-slash-commands", "--no-session-persistence"],
  };
}

/** What Claude Code printed, as a reply in the shape of the Messages API. */
export function toMessage(out, params) {
  const u = out.usage;
  const usage = {
    input_tokens: u.input_tokens + (u.cache_creation_input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0),
    output_tokens: u.output_tokens,
  };
  const answer = out.structured_output;
  if (answer === undefined) return { stop_reason: "end_turn", usage, content: [{ type: "text", text: String(out.result ?? "") }] };
  return params.tools
    ? { stop_reason: "tool_use", usage, content: [{ type: "tool_use", id: "edit", name: params.tools[0].name, input: answer }] }
    : { stop_reason: "end_turn", usage, content: [{ type: "text", text: JSON.stringify(answer) }] };
}

export function claudeCode({ dir, parallel = 3, log }) {
  const cwd = mkdtempSync(join(tmpdir(), "agent-format-cwd-")); // an empty folder, so no CLAUDE.md is read
  const replies = join(dir, "replies");
  mkdirSync(replies, { recursive: true });

  const ask = (params) => new Promise((done, fail) => {
    const { args, prompt } = commandFor(params);
    const child = execFile("claude", args, { cwd, env, maxBuffer: 1 << 26, timeout: 600000 }, (error, stdout, stderr) => {
      let out;
      try { out = JSON.parse(stdout); } catch { /* reported below */ }
      // A plan limit or a lost connection says nothing about the model: stop.
      if (!out || out.is_error) fail(new Error(`Claude Code stopped: ${out?.result ?? (stderr || error?.message || stdout).slice(0, 500)}`));
      else done(out);
    });
    child.stdin.on("error", () => {});
    child.stdin.end(prompt);
  });

  return {
    /** Every reply is saved as it arrives, so a stopped run goes on where it was. */
    async send(name, requests) {
      const results = {};
      const queue = [...requests];
      let failed = null;
      const worker = async () => {
        while (queue.length && !failed) {
          const { custom_id, params } = queue.shift();
          const key = createHash("sha256").update(JSON.stringify(params)).digest("hex").slice(0, 16);
          const path = join(replies, `${name}-${key}.json`);
          try {
            if (!existsSync(path)) writeFileSync(path, JSON.stringify(await ask(params)));
            results[custom_id] = { type: "succeeded", message: toMessage(JSON.parse(readFileSync(path, "utf8")), params) };
          } catch (error) { failed ??= error; }
        }
      };
      await Promise.all(Array.from({ length: parallel }, worker));
      if (failed) throw failed;
      log(`${name}: ${requests.length} replies`);
      return results;
    },
  };
}
