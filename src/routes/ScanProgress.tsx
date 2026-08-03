import { useState, useEffect } from "react";
import { CheckCircle, XCircle, Loader2, ArrowLeft } from "lucide-react";
import { type PendingImport } from "../App";
import { tauri, onImportProgress, type ImportProgress } from "../lib/tauri";

interface Props {
  pending: PendingImport;
  onBack: () => void;
  onDone: () => void;
}

const PHASE_LABELS: Record<ImportProgress["phase"], string> = {
  scanning: "scanning",
  decoding: "decoding messages",
  transcribing: "transcribing voice",
  uploading: "uploading",
  done: "done",
  error: "error",
};

export default function ScanProgress({ pending, onBack, onDone }: Props) {
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [history, setHistory] = useState<ImportProgress[]>([]);
  const [timedOut, setTimedOut] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let timeoutId: ReturnType<typeof setTimeout>;

    // Set up listener FIRST, then start the import
    onImportProgress((p) => {
      setTimedOut(false);
      clearTimeout(timeoutId);
      setProgress(p);
      setHistory((prev) => [...prev.slice(-50), p]);
    }).then((fn) => {
      unlisten = fn;

      // Now that the listener is registered, start the import
      startImport(pending).catch((e) => {
        const msg = typeof e === "string" ? e : (e as Error)?.message ?? String(e);
        setProgress({
          source: sourceLabel(pending) as ImportProgress["source"],
          phase: "error",
          read: 0,
          uploaded: 0,
          errors: 1,
          detail: msg,
        });
      });
    });

    timeoutId = setTimeout(() => setTimedOut(true), 10000);

    return () => {
      unlisten?.();
      clearTimeout(timeoutId);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  const isDone = progress?.phase === "done";
  const isError = progress?.phase === "error";

  return (
    <div className="max-w-2xl mx-auto p-8 space-y-6">
      <div className="flex items-center gap-3">
        <button onClick={onBack}
          className="font-mono text-xs text-neutral-400 hover:text-neutral-700 flex items-center gap-1">
          <ArrowLeft size={12} /> back
        </button>
        <h1 className="font-mono text-sm font-medium">
          {progress ? `importing ${progress.source}` : `starting ${sourceLabel(pending)}…`}
        </h1>
      </div>

      {!progress && timedOut && (
        <div className="border border-neutral-200 rounded-lg p-4 space-y-2">
          <p className="font-mono text-xs text-neutral-600">No response from import process.</p>
          <p className="text-xs text-neutral-400">
            Check the terminal running <code>tauri dev</code> for errors.
          </p>
          <button onClick={onDone} className="font-mono text-xs underline text-neutral-400 mt-1">← back</button>
        </div>
      )}

      {progress && (
        <div className="border border-neutral-200 rounded-lg p-5 space-y-4">
          <div className="flex items-center justify-between">
            <span className="font-mono text-xs text-neutral-500">
              {PHASE_LABELS[progress.phase]}
            </span>
            {isDone ? (
              <CheckCircle size={16} className="text-green-600" />
            ) : isError ? (
              <XCircle size={16} className="text-red-500" />
            ) : (
              <Loader2 size={16} className="animate-spin text-neutral-400" />
            )}
          </div>

          {isError && progress.detail && (
            <p className="font-mono text-xs text-red-500 bg-red-50 border border-red-200 rounded p-2">
              {progress.detail}
            </p>
          )}

          <div className="grid grid-cols-3 gap-4">
            <Stat label="read" value={progress.read} />
            <Stat
              label={isDone ? "new" : "processed"}
              value={isDone ? progress.uploaded : (progress.processed ?? progress.uploaded)}
            />
            <Stat label="errors" value={progress.errors} />
          </div>

          {progress.detail && (
            <p className={`font-mono text-[10px] break-all whitespace-pre-wrap ${progress.errors > 0 ? "text-red-500 bg-red-50 border border-red-200 rounded p-2" : "text-neutral-400"}`}>
              {progress.detail}
            </p>
          )}

          {progress.read > 0 && (
            <div className="w-full bg-neutral-100 rounded-full h-1">
              <div
                className="bg-neutral-900 h-1 rounded-full transition-all duration-300"
                style={{
                  width: isDone ? "100%" : `${Math.min(95, ((progress.processed ?? progress.uploaded) / progress.read) * 100)}%`,
                }}
              />
            </div>
          )}
        </div>
      )}

      {isDone && (
        <div className="space-y-3">
          <p className="font-mono text-xs text-neutral-500">
            {progress && progress.uploaded === 0 && progress.read > 0
              ? "All messages already uploaded — nothing new since last import."
              : "Import complete. Messages are uploaded to your WorkScanner server and will appear in your next scan."}
          </p>
          <button onClick={onDone}
            className="font-mono text-sm bg-neutral-900 text-white px-4 py-2 rounded hover:bg-neutral-700">
            back to sources
          </button>
        </div>
      )}

      {history.length > 1 && (
        <div className="space-y-1">
          <h3 className="font-mono text-[10px] text-neutral-400 uppercase tracking-wide">log</h3>
          <div className="font-mono text-[10px] text-neutral-400 space-y-0.5 max-h-40 overflow-auto">
            {history.slice(-20).map((p, i) => (
              <div key={i} className="flex gap-3">
                <span className="text-neutral-300">{p.source}</span>
                <span>{PHASE_LABELS[p.phase]}</span>
                {p.detail && <span className="truncate text-neutral-300">{p.detail}</span>}
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

function sourceLabel(p: PendingImport): string {
  switch (p.type) {
    case "imessage": return "imessage";
    case "whatsapp_db": return "whatsapp";
    case "whatsapp_txt": return "whatsapp";
    case "telegram": return "telegram";
  }
}

async function startImport(p: PendingImport): Promise<void> {
  switch (p.type) {
    case "imessage":
      await tauri.importImessage(p.since, p.maxGroupSize);
      break;
    case "whatsapp_db":
      await tauri.importWhatsappDb(p.since, p.maxGroupSize);
      break;
    case "whatsapp_txt":
      await tauri.importWhatsappTxt(p.paths);
      break;
    case "telegram":
      await tauri.importTelegram(p.path);
      break;
  }
}

function Stat({ label, value }: { label: string; value: number }) {
  return (
    <div className="space-y-0.5">
      <div className="font-mono text-lg font-medium">{value.toLocaleString()}</div>
      <div className="font-mono text-[10px] text-neutral-400">{label}</div>
    </div>
  );
}
