import { useEffect, useState } from "react";
import {
  ArrowDown,
  ArrowUp,
  BookA,
  Download,
  FileUp,
  FlaskConical,
  Pencil,
  Plus,
  Replace,
  Trash2,
} from "lucide-react";
import { previewReplacements } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type { ReplacementRule, VocabularyEntry } from "@/types/ipc";

function makeId(prefix: string): string {
  return typeof crypto !== "undefined" && "randomUUID" in crypto
    ? `${prefix}-${crypto.randomUUID().slice(0, 8)}`
    : `${prefix}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
}

function escapeCsvCell(value: string): string {
  if (/[",\r\n]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

function parseCsvRows(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let inQuotes = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"' && text[i + 1] === '"') {
        cell += '"';
        i += 1;
      } else if (ch === '"') {
        inQuotes = false;
      } else {
        cell += ch;
      }
      continue;
    }
    if (ch === '"') {
      inQuotes = true;
    } else if (ch === ",") {
      row.push(cell);
      cell = "";
    } else if (ch === "\n") {
      row.push(cell);
      if (row.some((item) => item.trim() !== "")) {
        rows.push(row);
      }
      row = [];
      cell = "";
    } else if (ch !== "\r") {
      cell += ch;
    }
  }
  if (cell.length > 0 || row.length > 0) {
    row.push(cell);
    if (row.some((item) => item.trim() !== "")) {
      rows.push(row);
    }
  }
  return rows;
}

export function VocabularyApp() {
  const { vocabulary, replacements, saveVocabulary, saveReplacements } = useAppStore();

  const [termInput, setTermInput] = useState("");
  const [noteInput, setNoteInput] = useState("");
  const [vocabPortText, setVocabPortText] = useState("");
  const [vocabPortOpen, setVocabPortOpen] = useState(false);

  const [editingRuleId, setEditingRuleId] = useState<string | null>(null);
  const [patternInput, setPatternInput] = useState("");
  const [replacementInput, setReplacementInput] = useState("");
  const [isRegex, setIsRegex] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(true);
  const [ruleEnabled, setRuleEnabled] = useState(true);

  const [rulesPortText, setRulesPortText] = useState("");
  const [rulesPortOpen, setRulesPortOpen] = useState(false);

  const [sampleText, setSampleText] = useState("Try ear dictation with dev@example.com.");
  const [previewOutput, setPreviewOutput] = useState("");
  const [previewError, setPreviewError] = useState<string | null>(null);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    void previewReplacements(sampleText, replacements)
      .then((output) => {
        if (!active) return;
        setPreviewOutput(output);
        setPreviewError(null);
      })
      .catch((error) => {
        if (!active) return;
        setPreviewError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      active = false;
    };
  }, [sampleText, replacements]);

  async function handleAddVocab(event: React.FormEvent) {
    event.preventDefault();
    const term = termInput.trim();
    if (!term) return;
    setErrorMessage(null);
    setStatusMessage(null);
    const note = noteInput.trim();
    const entry: VocabularyEntry = {
      id: makeId("term"),
      term,
      ...(note ? { note } : {}),
    };
    try {
      await saveVocabulary([...vocabulary, entry]);
      setTermInput("");
      setNoteInput("");
      setStatusMessage(`Added '${term}' to Custom Vocabulary.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleDeleteVocab(id: string) {
    setErrorMessage(null);
    try {
      await saveVocabulary(vocabulary.filter((item) => item.id !== id));
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  function exportVocabulary(format: "json" | "csv") {
    if (format === "json") {
      setVocabPortText(JSON.stringify(vocabulary, null, 2));
    } else {
      const header = "term,note";
      const lines = vocabulary.map(
        (entry) => `${escapeCsvCell(entry.term)},${escapeCsvCell(entry.note ?? "")}`,
      );
      setVocabPortText([header, ...lines].join("\n"));
    }
    setVocabPortOpen(true);
  }

  async function importVocabularyText() {
    const raw = vocabPortText.trim();
    if (!raw) return;
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      let parsed: VocabularyEntry[] = [];
      if (raw.startsWith("[")) {
        const items = JSON.parse(raw) as Partial<VocabularyEntry>[];
        if (!Array.isArray(items)) throw new Error("Vocabulary JSON must be an array.");
        parsed = items
          .filter((item) => typeof item.term === "string" && item.term.trim())
          .map((item) => ({
            id: item.id?.trim() || makeId("term"),
            term: item.term!.trim(),
            ...(item.note?.trim() ? { note: item.note.trim() } : {}),
          }));
      } else {
        const rows = parseCsvRows(raw);
        const start =
          rows[0]?.[0]?.trim().toLowerCase() === "term" ? 1 : 0;
        parsed = rows
          .slice(start)
          .filter((cols) => cols[0]?.trim())
          .map((cols) => {
            const note = cols[1]?.trim();
            return {
              id: makeId("term"),
              term: cols[0].trim(),
              ...(note ? { note } : {}),
            };
          });
      }
      const existingTerms = new Set(vocabulary.map((item) => item.term.toLowerCase()));
      const additions = parsed.filter((item) => !existingTerms.has(item.term.toLowerCase()));
      await saveVocabulary([...vocabulary, ...additions]);
      setStatusMessage(`Imported ${additions.length} new vocabulary term(s).`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  function resetRuleForm() {
    setEditingRuleId(null);
    setPatternInput("");
    setReplacementInput("");
    setIsRegex(false);
    setCaseSensitive(false);
    setWholeWord(true);
    setRuleEnabled(true);
  }

  function startEditRule(rule: ReplacementRule) {
    setEditingRuleId(rule.id);
    setPatternInput(rule.pattern);
    setReplacementInput(rule.replacement);
    setIsRegex(rule.isRegex);
    setCaseSensitive(rule.caseSensitive);
    setWholeWord(rule.wholeWord);
    setRuleEnabled(rule.enabled);
  }

  async function handleSaveRule(event: React.FormEvent) {
    event.preventDefault();
    if (!patternInput) {
      setErrorMessage("Replacement pattern must not be empty.");
      return;
    }
    setErrorMessage(null);
    setStatusMessage(null);
    const rule: ReplacementRule = {
      id: editingRuleId ?? makeId("rule"),
      pattern: patternInput,
      replacement: replacementInput,
      isRegex,
      caseSensitive,
      wholeWord,
      enabled: ruleEnabled,
    };
    try {
      const next = editingRuleId
        ? replacements.map((item) => (item.id === editingRuleId ? rule : item))
        : [...replacements, rule];
      await saveReplacements(next);
      setStatusMessage(editingRuleId ? "Updated replacement rule." : "Added replacement rule.");
      resetRuleForm();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function moveRule(index: number, delta: -1 | 1) {
    const target = index + delta;
    if (target < 0 || target >= replacements.length) return;
    const next = [...replacements];
    const [moved] = next.splice(index, 1);
    next.splice(target, 0, moved);
    await saveReplacements(next);
  }

  async function toggleRuleEnabled(rule: ReplacementRule) {
    const next = replacements.map((item) =>
      item.id === rule.id ? { ...item, enabled: !item.enabled } : item,
    );
    await saveReplacements(next);
  }

  async function deleteRule(id: string) {
    if (editingRuleId === id) resetRuleForm();
    await saveReplacements(replacements.filter((item) => item.id !== id));
  }

  function exportReplacements(format: "json" | "csv") {
    if (format === "json") {
      setRulesPortText(JSON.stringify(replacements, null, 2));
    } else {
      const header = "pattern,replacement,isRegex,caseSensitive,wholeWord,enabled";
      const lines = replacements.map((rule) =>
        [
          escapeCsvCell(rule.pattern),
          escapeCsvCell(rule.replacement),
          String(rule.isRegex),
          String(rule.caseSensitive),
          String(rule.wholeWord),
          String(rule.enabled),
        ].join(","),
      );
      setRulesPortText([header, ...lines].join("\n"));
    }
    setRulesPortOpen(true);
  }

  async function importReplacementsText() {
    const raw = rulesPortText.trim();
    if (!raw) return;
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      let imported: ReplacementRule[] = [];
      if (raw.startsWith("[")) {
        const items = JSON.parse(raw) as Partial<ReplacementRule>[];
        if (!Array.isArray(items)) throw new Error("Replacements JSON must be an array.");
        imported = items
          .filter((item) => typeof item.pattern === "string" && item.pattern.length > 0)
          .map((item) => ({
            id: item.id?.trim() || makeId("rule"),
            pattern: item.pattern!,
            replacement: typeof item.replacement === "string" ? item.replacement : "",
            isRegex: Boolean(item.isRegex),
            caseSensitive: Boolean(item.caseSensitive),
            wholeWord: item.wholeWord ?? true,
            enabled: item.enabled ?? true,
          }));
      } else {
        const rows = parseCsvRows(raw);
        const start =
          rows[0]?.[0]?.trim().toLowerCase() === "pattern" ? 1 : 0;
        imported = rows
          .slice(start)
          .filter((cols) => cols[0]?.length > 0)
          .map((cols) => ({
            id: makeId("rule"),
            pattern: cols[0],
            replacement: cols[1] ?? "",
            isRegex: cols[2]?.trim().toLowerCase() === "true",
            caseSensitive: cols[3]?.trim().toLowerCase() === "true",
            wholeWord: cols[4] === undefined ? true : cols[4].trim().toLowerCase() === "true",
            enabled: cols[5] === undefined ? true : cols[5].trim().toLowerCase() === "true",
          }));
      }
      await saveReplacements([...replacements, ...imported]);
      setStatusMessage(`Imported ${imported.length} replacement rule(s).`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  return (
    <div className="space-y-6 max-w-5xl" data-testid="vocabulary-view">
      <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <BookA className="h-4 w-4 text-indigo-400" />
            <div>
              <h2 className="text-sm font-medium text-zinc-200">
                Custom Vocabulary ({vocabulary.length})
              </h2>
              <p className="text-xs text-zinc-500">
                Proper nouns and technical spellings injected into Stage 1 STT &amp; Stage 2 LLM
                prompts.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => exportVocabulary("csv")}
              data-testid="export-vocab-csv-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <Download className="h-3 w-3" />
              <span>Export CSV</span>
            </button>
            <button
              type="button"
              onClick={() => exportVocabulary("json")}
              data-testid="export-vocab-json-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <Download className="h-3 w-3" />
              <span>Export JSON</span>
            </button>
            <button
              type="button"
              onClick={() => setVocabPortOpen((open) => !open)}
              data-testid="toggle-vocab-import-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <FileUp className="h-3 w-3" />
              <span>Import CSV/JSON</span>
            </button>
          </div>
        </div>

        <form onSubmit={handleAddVocab} className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]">
          <input
            type="text"
            value={termInput}
            onChange={(event) => setTermInput(event.target.value)}
            placeholder="Term (e.g. Parakeet, Tauri, Whisper)"
            data-testid="vocab-term-input"
            className="rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
          />
          <input
            type="text"
            value={noteInput}
            onChange={(event) => setNoteInput(event.target.value)}
            placeholder="Optional pronunciation/context note"
            data-testid="vocab-note-input"
            className="rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
          />
          <button
            type="submit"
            disabled={!termInput.trim()}
            data-testid="add-vocab-btn"
            className="inline-flex items-center gap-1 rounded-lg bg-indigo-500 px-3 py-2 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-40"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>Add Term</span>
          </button>
        </form>

        {vocabPortOpen && (
          <div className="rounded-lg border border-zinc-800 bg-zinc-950/70 p-3 space-y-2">
            <textarea
              rows={4}
              value={vocabPortText}
              onChange={(event) => setVocabPortText(event.target.value)}
              placeholder="Paste CSV (term,note) or JSON array..."
              data-testid="vocab-port-textarea"
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-2 font-mono text-[11px] text-zinc-200 focus:border-indigo-500 focus:outline-none"
            />
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void importVocabularyText()}
                data-testid="import-vocab-confirm-btn"
                className="rounded-md bg-indigo-500 px-3 py-1.5 text-[11px] font-medium text-white hover:bg-indigo-400"
              >
                Import Terms
              </button>
              <button
                type="button"
                onClick={() => setVocabPortOpen(false)}
                className="rounded-md bg-zinc-800 px-3 py-1.5 text-[11px] text-zinc-300 hover:bg-zinc-700"
              >
                Close
              </button>
            </div>
          </div>
        )}

        {vocabulary.length === 0 ? (
          <p className="text-xs text-zinc-500">No custom vocabulary terms saved yet.</p>
        ) : (
          <div className="flex flex-wrap gap-2" data-testid="vocab-list">
            {vocabulary.map((entry) => (
              <span
                key={entry.id}
                data-testid={`vocab-item-${entry.term}`}
                className="inline-flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-200"
              >
                <span className="font-medium">{entry.term}</span>
                {entry.note && <span className="text-[11px] text-zinc-500">· {entry.note}</span>}
                <button
                  type="button"
                  onClick={() => void handleDeleteVocab(entry.id)}
                  aria-label={`Delete ${entry.term}`}
                  className="text-zinc-500 hover:text-rose-400"
                >
                  <Trash2 className="h-3 w-3" />
                </button>
              </span>
            ))}
          </div>
        )}
      </section>

      <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Replace className="h-4 w-4 text-indigo-400" />
            <div>
              <h2 className="text-sm font-medium text-zinc-200">
                Deterministic Text Replacements ({replacements.length})
              </h2>
              <p className="text-xs text-zinc-500">
                Ordered literal or regex substitutions applied after STT and LLM post-processing.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => exportReplacements("csv")}
              data-testid="export-rules-csv-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <Download className="h-3 w-3" />
              <span>Export CSV</span>
            </button>
            <button
              type="button"
              onClick={() => exportReplacements("json")}
              data-testid="export-rules-json-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <Download className="h-3 w-3" />
              <span>Export JSON</span>
            </button>
            <button
              type="button"
              onClick={() => setRulesPortOpen((open) => !open)}
              data-testid="toggle-rules-import-btn"
              className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] text-zinc-200 hover:bg-zinc-700"
            >
              <FileUp className="h-3 w-3" />
              <span>Import CSV/JSON</span>
            </button>
          </div>
        </div>

        <form onSubmit={handleSaveRule} className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3.5 space-y-3">
          <div className="grid gap-2 sm:grid-cols-2">
            <input
              type="text"
              value={patternInput}
              onChange={(event) => setPatternInput(event.target.value)}
              placeholder="Find pattern (literal or regex)"
              data-testid="rule-pattern-input"
              className="rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
            />
            <input
              type="text"
              value={replacementInput}
              onChange={(event) => setReplacementInput(event.target.value)}
              placeholder="Replace with (supports $1 captures for regex)"
              data-testid="rule-replacement-input"
              className="rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-4 text-xs text-zinc-300">
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={isRegex}
                  onChange={(event) => setIsRegex(event.target.checked)}
                  data-testid="rule-regex-checkbox"
                  className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                />
                <span>Regex</span>
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={caseSensitive}
                  onChange={(event) => setCaseSensitive(event.target.checked)}
                  data-testid="rule-case-checkbox"
                  className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                />
                <span>Case-sensitive</span>
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={wholeWord}
                  onChange={(event) => setWholeWord(event.target.checked)}
                  data-testid="rule-whole-word-checkbox"
                  className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                />
                <span>Whole word</span>
              </label>
              <label className="flex items-center gap-1.5">
                <input
                  type="checkbox"
                  checked={ruleEnabled}
                  onChange={(event) => setRuleEnabled(event.target.checked)}
                  className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                />
                <span>Enabled</span>
              </label>
            </div>

            <div className="flex items-center gap-2">
              {editingRuleId && (
                <button
                  type="button"
                  onClick={resetRuleForm}
                  className="rounded-lg bg-zinc-800 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-700"
                >
                  Cancel
                </button>
              )}
              <button
                type="submit"
                disabled={!patternInput}
                data-testid="save-rule-btn"
                className="inline-flex items-center gap-1 rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-40"
              >
                <Plus className="h-3.5 w-3.5" />
                <span>{editingRuleId ? "Update Rule" : "Add Rule"}</span>
              </button>
            </div>
          </div>
        </form>

        {rulesPortOpen && (
          <div className="rounded-lg border border-zinc-800 bg-zinc-950/70 p-3 space-y-2">
            <textarea
              rows={4}
              value={rulesPortText}
              onChange={(event) => setRulesPortText(event.target.value)}
              placeholder="Paste CSV (pattern,replacement,isRegex,caseSensitive,wholeWord,enabled) or JSON array..."
              data-testid="rules-port-textarea"
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-2 font-mono text-[11px] text-zinc-200 focus:border-indigo-500 focus:outline-none"
            />
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void importReplacementsText()}
                data-testid="import-rules-confirm-btn"
                className="rounded-md bg-indigo-500 px-3 py-1.5 text-[11px] font-medium text-white hover:bg-indigo-400"
              >
                Import Rules
              </button>
              <button
                type="button"
                onClick={() => setRulesPortOpen(false)}
                className="rounded-md bg-zinc-800 px-3 py-1.5 text-[11px] text-zinc-300 hover:bg-zinc-700"
              >
                Close
              </button>
            </div>
          </div>
        )}

        {replacements.length === 0 ? (
          <p className="text-xs text-zinc-500">No replacement rules saved yet.</p>
        ) : (
          <div className="space-y-1.5" data-testid="replacements-list">
            {replacements.map((rule, index) => (
              <div
                key={rule.id}
                data-testid={`replacement-row-${index}`}
                className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs"
              >
                <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                  <input
                    type="checkbox"
                    checked={rule.enabled}
                    onChange={() => void toggleRuleEnabled(rule)}
                    aria-label={`Toggle rule ${rule.pattern}`}
                    className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                  />
                  <code className="rounded bg-zinc-900 px-1.5 py-0.5 text-zinc-100">
                    {rule.pattern}
                  </code>
                  <span className="text-zinc-500">→</span>
                  <code className="rounded bg-zinc-900 px-1.5 py-0.5 text-emerald-300">
                    {rule.replacement || '""'}
                  </code>
                  {rule.isRegex && (
                    <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] text-indigo-300">
                      regex
                    </span>
                  )}
                  {rule.caseSensitive && (
                    <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-300">
                      case
                    </span>
                  )}
                  {rule.wholeWord && (
                    <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-300">
                      word
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => void moveRule(index, -1)}
                    disabled={index === 0}
                    data-testid={`move-up-${index}`}
                    aria-label="Move rule up"
                    className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-30"
                  >
                    <ArrowUp className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void moveRule(index, 1)}
                    disabled={index === replacements.length - 1}
                    data-testid={`move-down-${index}`}
                    aria-label="Move rule down"
                    className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-30"
                  >
                    <ArrowDown className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => startEditRule(rule)}
                    aria-label="Edit rule"
                    className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void deleteRule(rule.id)}
                    aria-label="Delete rule"
                    className="rounded p-1 text-zinc-400 hover:bg-zinc-800 hover:text-rose-400"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}

        <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3.5 space-y-2.5">
          <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
            <FlaskConical className="h-3.5 w-3.5 text-indigo-400" />
            <span>Live Replacement &amp; Regex Tester</span>
          </div>
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block space-y-1 text-xs">
              <span className="text-zinc-400">Sample Input</span>
              <textarea
                rows={3}
                value={sampleText}
                onChange={(event) => setSampleText(event.target.value)}
                data-testid="replacements-test-input"
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-2.5 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
              />
            </label>
            <div className="space-y-1 text-xs">
              <span className="text-zinc-400">Live Output</span>
              <div
                data-testid="replacements-test-output"
                className={`min-h-[76px] whitespace-pre-wrap rounded-lg border p-2.5 text-xs ${
                  previewError
                    ? "border-rose-500/40 bg-rose-500/10 text-rose-300"
                    : "border-zinc-800 bg-zinc-950 text-emerald-300"
                }`}
              >
                {previewError ?? previewOutput}
              </div>
            </div>
          </div>
        </div>
      </section>

      {statusMessage && (
        <p className="text-xs text-emerald-400" role="status" data-testid="vocabulary-status">
          {statusMessage}
        </p>
      )}
      {errorMessage && (
        <p className="text-xs text-rose-400" role="alert" data-testid="vocabulary-error">
          {errorMessage}
        </p>
      )}
    </div>
  );
}
