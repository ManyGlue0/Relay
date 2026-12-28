import { AnimatePresence, motion } from "framer-motion";
import { ChevronRight, ListChecks } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { AGENT_SERVER, HOSTED_SERVER, SKILLS_SERVER, WEB_SERVER, type Message, type Part } from "../lib/api";
import { spring } from "../lib/motion";

type ToolPart = Extract<Part, { type: "tool" }>;
type Item = { part: Part; index: number };
/** A reply, in pieces: finished steps in a row together, everything else alone. */
export type Segment = { steps: Item[] } | { one: Item };

/** What folds away once it's over: steps that worked, and the thinking between
 *  them. Approvals, questions, failures and refusals stay in sight. */
function folds(p: Part): boolean {
  if (p.type === "reasoning") return true;
  if (p.type !== "tool" || p.tool === "ask_user" || p.tool === "summarize") return false;
  return p.status === "done" || !!p.detail?.skipped;
}

export function segments(parts: Part[], live: boolean): Segment[] {
  const out: Segment[] = [];
  let run: Item[] = [];
  const close = () => {
    // Thinking on its own (before an answer, say) stays as it is.
    if (run.some((x) => x.part.type === "tool")) out.push({ steps: run });
    else out.push(...run.map((one) => ({ one })));
    run = [];
  };
  parts.forEach((part, index) => {
    // Models put blank lines between their calls.
    if (part.type === "text" && !part.text.trim()) return;
    if (folds(part) && !(live && index === parts.length - 1 && part.type === "reasoning")) {
      run.push({ part, index });
      return;
    }
    close();
    out.push({ one: { part, index } });
  });
  close();
  return out;
}

const count = (n: number, one: string, many = `${one}s`) => (n === 1 ? `1 ${one}` : `${n} ${many}`);

/** "Read 3 files, edited 2 files, ran 1 command", and the lines changed. */
function summary(tools: ToolPart[]): { text: string; added: number; removed: number } {
  const paths = { read: new Set<string>(), made: new Set<string>(), edited: new Set<string>(), deleted: new Set<string>() };
  let searched = 0;
  let ran = 0;
  let web = 0;
  let other = 0;
  let added = 0;
  let removed = 0;
  for (const p of tools) {
    if (p.detail?.skipped) continue;
    let path = p.detail?.path ?? "";
    if (!path) {
      try {
        path = String((JSON.parse(p.arguments) as { path?: string }).path ?? p.id);
      } catch {
        path = p.id;
      }
    }
    added += p.detail?.diff?.added ?? 0;
    removed += p.detail?.diff?.removed ?? 0;
    if (p.serverId === WEB_SERVER || p.serverId === HOSTED_SERVER) web++;
    else if (p.serverId !== AGENT_SERVER) other++;
    else if (p.tool === "read_file") paths.read.add(path);
    else if (p.tool === "list" || p.tool === "search") searched++;
    else if (p.tool === "write_file" && p.detail?.created) paths.made.add(path);
    else if (p.tool === "write_file" || p.tool === "edit_file") paths.edited.add(path);
    else if (p.tool === "delete_path") paths.deleted.add(path);
    else if (p.tool !== "todo") ran++;
  }
  for (const p of paths.made) paths.edited.delete(p);
  const said = [
    paths.read.size && `read ${count(paths.read.size, "file")}`,
    searched && "looked through the folder",
    paths.made.size && `created ${count(paths.made.size, "file")}`,
    paths.edited.size && `edited ${count(paths.edited.size, "file")}`,
    paths.deleted.size && `deleted ${count(paths.deleted.size, "file")}`,
    ran && `ran ${count(ran, "command")}`,
    web && "searched the web",
    other && `used ${count(other, "tool")}`,
  ].filter(Boolean) as string[];
  const text = said.join(", ") || "updated the to-do list";
  return { text: text[0].toUpperCase() + text.slice(1), added, removed };
}

/** The model's own words for a step. */
function explained(p: ToolPart): string {
  if (p.serverId === SKILLS_SERVER) return "";
  try {
    const d = (JSON.parse(p.arguments) as { description?: unknown }).description;
    return typeof d === "string" ? d.trim() : "";
  } catch {
    return "";
  }
}

/** Finished steps in one line; open, each is a row (`render`). */
export function StepGroup({ items, render }: { items: Item[]; render: (x: Item) => ReactNode }) {
  const [open, setOpen] = useState(false);
  const tools = items.map((x) => x.part).filter((p): p is ToolPart => p.type === "tool");
  const s = summary(tools);
  // One step says what it did in the model's words.
  const text = (tools.length === 1 && explained(tools[0])) || s.text;
  return (
    <div className={`steps ${open ? "open" : ""}`}>
      <button className="steps-head" aria-expanded={open} title={open ? "Fold these steps" : "Show these steps"} onClick={() => setOpen(!open)}>
        <ListChecks size={14} />
        <span className="steps-text">{text}</span>
        {(s.added > 0 || s.removed > 0) && (
          <span className="diff-stat">
            {s.added > 0 && <span className="add">+{s.added}</span>}
            {s.removed > 0 && <span className="del">−{s.removed}</span>}
          </span>
        )}
        <motion.span className="pill-chev" animate={{ rotate: open ? 90 : 0 }} transition={spring}>
          <ChevronRight size={14} />
        </motion.span>
      </button>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            className="fold"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1 }}
            exit={{ height: 0, opacity: 0 }}
            transition={{ height: { type: "spring", stiffness: 420, damping: 40 }, opacity: { duration: 0.18 } }}
          >
            <div className="steps-list">{items.map(render)}</div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

/** Nothing has come for a moment, and nothing on screen says why (a server
 *  that hands over a tool call only once it's whole, a prompt being read). */
export function useQuiet(message: Message, streaming: boolean): boolean {
  const [quiet, setQuiet] = useState(false);
  useEffect(() => {
    setQuiet(false);
    if (!streaming) return;
    const t = setTimeout(() => setQuiet(true), 2000);
    return () => clearTimeout(t);
  }, [message.seq, message.parts, streaming]);
  const last = message.parts?.[message.parts.length - 1];
  return quiet && !(last?.type === "tool" && last.status !== "done" && last.status !== "error" && last.status !== "denied" && last.status !== "blocked");
}
