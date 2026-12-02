import { useState, type KeyboardEvent } from "react";
import { Keyboard } from "lucide-react";

interface HotkeyRecorderProps {
  label: string;
  value: string;
  onChange: (nextChord: string) => void;
  testId?: string;
  description?: string;
}

function normalizeSingleModifier(code: string): string | null {
  switch (code) {
    case "AltLeft":
      return "LeftAlt";
    case "AltRight":
      return "RightAlt";
    case "ControlLeft":
      return "LeftCtrl";
    case "ControlRight":
      return "RightCtrl";
    case "ShiftLeft":
      return "LeftShift";
    case "ShiftRight":
      return "RightShift";
    case "MetaLeft":
      return "LeftMeta";
    case "MetaRight":
      return "RightMeta";
    default:
      return null;
  }
}

function formatKeyEvent(event: KeyboardEvent<HTMLElement>): string | null {
  const singleMod = normalizeSingleModifier(event.code);
  const modifierKey =
    event.key === "Control" ||
    event.key === "Shift" ||
    event.key === "Alt" ||
    event.key === "Meta";

  if (modifierKey) {
    const activeCount =
      Number(event.ctrlKey) + Number(event.altKey) + Number(event.shiftKey) + Number(event.metaKey);
    if (activeCount <= 1 && singleMod) {
      return singleMod;
    }
    return null;
  }

  let primary: string | null = null;
  if (event.code === "Space" || event.key === " ") {
    primary = "Space";
  } else if (event.key === "Escape") {
    primary = "Escape";
  } else if (event.key === "Enter") {
    primary = "Enter";
  } else if (event.key === "Tab") {
    primary = "Tab";
  } else if (/^F([1-9]|1\d|2[0-4])$/i.test(event.key)) {
    primary = event.key.toUpperCase();
  } else if (/^[a-zA-Z0-9]$/.test(event.key)) {
    primary = event.key.toUpperCase();
  }
  if (!primary) {
    return null;
  }

  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Meta");
  parts.push(primary);
  return parts.join("+");
}

export function HotkeyRecorder({
  label,
  value,
  onChange,
  testId,
  description,
}: HotkeyRecorderProps) {
  const [capturing, setCapturing] = useState(false);

  function handleKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    if (!capturing) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    const chord = formatKeyEvent(event);
    if (chord) {
      onChange(chord);
      setCapturing(false);
    }
  }

  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-zinc-200">{label}</span>
        {description && <span className="text-[11px] text-zinc-500">{description}</span>}
      </div>
      <div className="flex items-center gap-2">
        <input
          type="text"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className="flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-1.5 font-mono text-xs text-zinc-100 outline-none focus:border-indigo-500"
          data-testid={testId ? `${testId}-input` : undefined}
        />
        <button
          type="button"
          onClick={() => setCapturing((prev) => !prev)}
          onKeyDown={handleKeyDown}
          onBlur={() => setCapturing(false)}
          className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors ${
            capturing
              ? "border-indigo-400 bg-indigo-500/20 text-indigo-200"
              : "border-zinc-700 bg-zinc-900 text-zinc-200 hover:border-zinc-500"
          }`}
          data-testid={testId ? `${testId}-record-btn` : undefined}
        >
          <Keyboard className="h-3.5 w-3.5" />
          {capturing ? "Press keys..." : "Record"}
        </button>
      </div>
    </div>
  );
}
