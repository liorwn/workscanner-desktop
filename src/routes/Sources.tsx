import { useState, useEffect } from "react";
import { MessageSquare, Shield, ShieldCheck, FolderOpen, Upload } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { type PendingImport } from "../App";
import { tauri, type AuthState, type FdaStatus, type ImportStats } from "../lib/tauri";

type Source = "imessage" | "whatsapp" | "telegram";

interface Props {
  auth: AuthState;
  onStartScan: (p: PendingImport) => void;
}

export default function Sources({ auth, onStartScan }: Props) {
  const [tab, setTab] = useState<Source>("imessage");
  const [fdaStatus, setFdaStatus] = useState<FdaStatus | null>(null);
  const [checking, setChecking] = useState(false);
  const ninetyDaysAgo = new Date(Date.now() - 90 * 24 * 60 * 60 * 1000).toISOString().split("T")[0];
  const [since, setSince] = useState(ninetyDaysAgo);
  const [imessageError, setImessageError] = useState<string | null>(null);
  const [importStats, setImportStats] = useState<ImportStats>({});

  useEffect(() => {
    tauri.getImportStats().then(setImportStats).catch(() => {});
  }, []);

  async function checkFda() {
    setChecking(true);
    try {
      const s = await tauri.fdaCheck();
      setFdaStatus(s);
    } finally {
      setChecking(false);
    }
  }

  async function pickWhatsappTxt() {
    const selected = await openDialog({
      multiple: true,
      filters: [{ name: "WhatsApp Export", extensions: ["txt", "zip"] }],
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    onStartScan({ type: "whatsapp_txt", paths });
  }

  async function pickTelegramJson() {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "Telegram Export", extensions: ["json"] }],
    });
    if (!selected) return;
    const path = Array.isArray(selected) ? selected[0] : selected;
    onStartScan({ type: "telegram", path });
  }

  return (
    <div className="max-w-2xl mx-auto p-8 space-y-6">
      <div className="flex items-center gap-1 border-b border-neutral-200">
        {(["imessage", "whatsapp", "telegram"] as Source[]).map((s) => {
          const stat = importStats[s];
          return (
            <button
              key={s}
              onClick={() => setTab(s)}
              className={`font-mono text-xs px-4 py-2 border-b-2 -mb-px transition-colors flex items-center gap-1.5 ${
                tab === s
                  ? "border-neutral-900 text-neutral-900"
                  : "border-transparent text-neutral-400 hover:text-neutral-600"
              }`}
            >
              {s}
              {stat && stat.count > 0 && (
                <span className="font-mono text-[9px] bg-neutral-100 text-neutral-500 px-1 rounded">
                  {stat.count.toLocaleString()}
                </span>
              )}
            </button>
          );
        })}
      </div>

      {tab === "imessage" && (
        <IMessageTab
          fdaStatus={fdaStatus}
          checking={checking}
          since={since}
          setSince={setSince}
          onCheck={checkFda}
          onOpenSettings={() => tauri.openFdaSettings()}
          onRecheck={checkFda}
          onStart={(maxGroupSize) => {
            setImessageError(null);
            onStartScan({ type: "imessage", since: since || null, maxGroupSize });
          }}
          importError={imessageError}
        />
      )}

      {tab === "whatsapp" && (
        <WhatsAppTab
          onStartDb={(since, maxGroupSize) => onStartScan({ type: "whatsapp_db", since, maxGroupSize })}
          onPickTxt={pickWhatsappTxt}
        />
      )}

      {tab === "telegram" && (
        <TelegramTab onPick={pickTelegramJson} />
      )}
    </div>
  );
}

function IMessageTab({
  fdaStatus, checking, since, setSince,
  onCheck, onOpenSettings, onRecheck, onStart, importError,
}: {
  fdaStatus: FdaStatus | null;
  checking: boolean;
  since: string;
  setSince: (v: string) => void;
  onCheck: () => void;
  onOpenSettings: () => void;
  onRecheck: () => void;
  onStart: (maxGroupSize: number) => void;
  importError: string | null;
}) {
  const [maxGroupSize, setMaxGroupSize] = useState(50);

  return (
    <div className="space-y-5">
      <div>
        <h2 className="font-mono text-sm font-medium">imessage</h2>
        <p className="text-xs text-neutral-500 mt-1">
          Reads directly from your local Messages database. Requires Full Disk Access.
        </p>
      </div>

      <div className="border border-neutral-200 rounded-lg p-4 space-y-3">
        <div className="flex items-center justify-between">
          <span className="font-mono text-xs">full disk access</span>
          {fdaStatus === null ? (
            <button onClick={onCheck} disabled={checking}
              className="font-mono text-xs underline underline-offset-2 text-neutral-500 hover:text-neutral-700 disabled:opacity-40">
              {checking ? "checking…" : "check"}
            </button>
          ) : fdaStatus.granted ? (
            <span className="flex items-center gap-1 font-mono text-xs text-green-700">
              <ShieldCheck size={12} /> granted
            </span>
          ) : (
            <span className="flex items-center gap-1 font-mono text-xs text-red-500">
              <Shield size={12} /> not granted
            </span>
          )}
        </div>

        {fdaStatus && !fdaStatus.granted && (
          <div className="space-y-2">
            <div className="bg-amber-50 border border-amber-200 rounded p-3 space-y-2">
              <p className="font-mono text-xs text-amber-800 font-medium">Add the dev binary to Full Disk Access</p>
              <p className="text-[11px] text-amber-700">
                macOS Sequoia requires granting FDA to the binary directly. Open FDA settings, click <strong>+</strong>, press <strong>⌘⇧G</strong> in the file picker, paste the path below, and click Open.
              </p>
              {fdaStatus.reason?.includes("Binary path:") && (
                <code className="block font-mono text-[10px] text-amber-900 bg-amber-100 border border-amber-300 rounded px-2 py-1.5 break-all select-all">
                  {fdaStatus.reason.replace("Permission denied. Binary path: ", "")}
                </code>
              )}
            </div>
            <div className="flex gap-2">
              <button onClick={onOpenSettings}
                className="font-mono text-xs border border-neutral-200 rounded px-3 py-1.5 hover:border-neutral-400">
                open FDA settings
              </button>
              <button onClick={onRecheck}
                className="font-mono text-xs border border-neutral-200 rounded px-3 py-1.5 hover:border-neutral-400">
                re-check
              </button>
            </div>
          </div>
        )}
      </div>

      <div className="flex gap-4">
        <div className="space-y-1.5">
          <label className="font-mono text-xs text-neutral-500">import since</label>
          <input type="date" value={since} onChange={(e) => setSince(e.target.value)}
            className="font-mono text-xs border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400" />
        </div>
        <div className="space-y-1.5">
          <label className="font-mono text-xs text-neutral-500">max group size</label>
          <input type="number" min={1} max={500} value={maxGroupSize} onChange={(e) => setMaxGroupSize(Number(e.target.value))}
            className="font-mono text-xs border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400 w-20" />
        </div>
      </div>
      <p className="text-[11px] text-neutral-400">1:1 chats always included. Only chats where you&apos;ve sent messages are imported. Groups larger than the limit are skipped.</p>

      {importError && (
        <div className="border border-red-200 bg-red-50 rounded p-3">
          <p className="font-mono text-xs text-red-600">{importError}</p>
        </div>
      )}

      <button onClick={() => onStart(maxGroupSize)}
        className="flex items-center gap-2 font-mono text-sm bg-neutral-900 text-white px-4 py-2 rounded hover:bg-neutral-700">
        <MessageSquare size={14} /> import imessages
      </button>
    </div>
  );
}

function WhatsAppTab({ onStartDb, onPickTxt }: { onStartDb: (since: string | null, maxGroupSize: number) => void; onPickTxt: () => void }) {
  const ninetyDaysAgo = new Date(Date.now() - 90 * 24 * 60 * 60 * 1000).toISOString().split("T")[0];
  const [since, setSince] = useState(ninetyDaysAgo);
  const [maxGroupSize, setMaxGroupSize] = useState(10);

  return (
    <div className="space-y-5">
      <div>
        <h2 className="font-mono text-sm font-medium">whatsapp</h2>
        <p className="text-xs text-neutral-500 mt-1">
          Two options: read from WhatsApp Desktop database, or drop exported .txt chat files.
        </p>
      </div>
      <div className="space-y-3">
        <div className="border border-neutral-200 rounded-lg p-4 space-y-3">
          <h3 className="font-mono text-xs font-medium">option 1 — database (recommended)</h3>
          <p className="text-xs text-neutral-500">
            Reads from WhatsApp Desktop&apos;s ChatStorage.sqlite. WhatsApp Desktop must be installed.
          </p>
          <div className="flex gap-4">
            <div className="space-y-1.5">
              <label className="font-mono text-xs text-neutral-500">import since</label>
              <input type="date" value={since} onChange={(e) => setSince(e.target.value)}
                className="font-mono text-xs border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400" />
            </div>
            <div className="space-y-1.5">
              <label className="font-mono text-xs text-neutral-500">max group size</label>
              <input type="number" min={1} max={500} value={maxGroupSize} onChange={(e) => setMaxGroupSize(Number(e.target.value))}
                className="font-mono text-xs border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400 w-20" />
            </div>
          </div>
          <p className="text-[11px] text-neutral-400">1:1 chats always included. Groups with more members than the limit are skipped.</p>
          <button onClick={() => onStartDb(since || null, maxGroupSize)}
            className="flex items-center gap-2 font-mono text-xs bg-neutral-900 text-white px-3 py-1.5 rounded hover:bg-neutral-700">
            <MessageSquare size={12} /> import from database
          </button>
        </div>
        <div className="border border-neutral-200 rounded-lg p-4 space-y-2">
          <h3 className="font-mono text-xs font-medium">option 2 — exported chats</h3>
          <p className="text-xs text-neutral-500">
            On your iPhone: open a chat → ••• → Export Chat → Without Media → share to Mac.
          </p>
          <button onClick={onPickTxt}
            className="flex items-center gap-2 font-mono text-xs border border-neutral-200 rounded px-3 py-1.5 hover:border-neutral-400">
            <FolderOpen size={12} /> pick .txt files
          </button>
        </div>
      </div>
    </div>
  );
}

function TelegramTab({ onPick }: { onPick: () => void }) {
  return (
    <div className="space-y-5">
      <div>
        <h2 className="font-mono text-sm font-medium">telegram</h2>
        <p className="text-xs text-neutral-500 mt-1">
          Export your chats from Telegram Desktop, then pick the <code className="bg-neutral-100 px-1 rounded">result.json</code> file.
        </p>
      </div>

      <div className="border border-neutral-200 rounded-lg p-4 space-y-3">
        <h3 className="font-mono text-xs font-medium">option 1 — export all chats</h3>
        <ol className="text-xs text-neutral-500 space-y-1.5 list-decimal list-inside">
          <li>Open Telegram Desktop</li>
          <li>Click the <span className="font-medium text-neutral-700">≡</span> menu (top-left) → <span className="font-medium text-neutral-700">Settings</span></li>
          <li><span className="font-medium text-neutral-700">Advanced</span> → <span className="font-medium text-neutral-700">Export Telegram Data</span></li>
          <li>Select chats to include, set format to <span className="font-medium text-neutral-700">Machine-readable JSON</span></li>
          <li>Click Export — it saves a folder; pick <code className="bg-neutral-100 px-1 rounded">result.json</code> from inside it</li>
        </ol>
      </div>

      <div className="border border-neutral-200 rounded-lg p-4 space-y-3">
        <h3 className="font-mono text-xs font-medium">option 2 — export one chat</h3>
        <ol className="text-xs text-neutral-500 space-y-1.5 list-decimal list-inside">
          <li>Open the chat you want in Telegram Desktop</li>
          <li>Click the <span className="font-medium text-neutral-700">⋮</span> menu (top-right of chat) → <span className="font-medium text-neutral-700">Export chat history</span></li>
          <li>Format: <span className="font-medium text-neutral-700">Machine-readable JSON</span>, then Export</li>
          <li>Pick the <code className="bg-neutral-100 px-1 rounded">result.json</code> from the exported folder</li>
        </ol>
      </div>

      <p className="text-[11px] text-neutral-400">
        Note: first-time exports may require confirming from another Telegram device.
      </p>

      <button onClick={onPick}
        className="flex items-center gap-2 font-mono text-sm bg-neutral-900 text-white px-4 py-2 rounded hover:bg-neutral-700">
        <Upload size={14} /> pick result.json
      </button>
    </div>
  );
}
