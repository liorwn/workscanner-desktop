import { useState } from "react";
import { Loader2, KeyRound, ArrowRight, ExternalLink } from "lucide-react";
import { open as openUrl } from "@tauri-apps/plugin-shell";
import { tauri, type AuthState } from "../lib/tauri";

export default function Onboarding({ onAuthenticated }: { onAuthenticated: (a: AuthState) => void }) {
  const [key, setKey] = useState("");
  const [apiUrl, setApiUrl] = useState("http://localhost:3000");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function submit() {
    if (!key.startsWith("wsk_")) {
      setError("Invalid key format. Expected prefix wsk_…");
      return;
    }
    setError(null);
    setSubmitting(true);
    try {
      const next = await tauri.setApiKey(key.trim(), apiUrl.trim());
      onAuthenticated(next);
    } catch (e) {
      setError(typeof e === "string" ? e : (e as Error).message ?? "Failed to authenticate");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="max-w-xl mx-auto p-10 space-y-8">
      <div>
        <h1 className="font-mono text-2xl font-medium tracking-tight">welcome</h1>
        <p className="text-sm text-neutral-500 mt-2">
          Point this app at your WorkScanner server and paste an API key. The key is stored
          locally in <code className="bg-neutral-100 px-1 rounded">~/.config/workscanner/config.json</code> (readable
          only by your user account).
        </p>
      </div>

      <div className="border border-neutral-200 rounded-lg p-5 space-y-3">
        <h2 className="font-mono text-sm font-medium flex items-center gap-2">
          <KeyRound size={14} /> get an api key
        </h2>
        <p className="text-xs text-neutral-500">
          Generate a key in your WorkScanner server under Settings → Bridge.
        </p>
        <button
          onClick={() => openUrl(`${apiUrl.trim().replace(/\/+$/, "")}/settings/bridge`)}
          className="inline-flex items-center gap-1.5 text-xs font-mono underline underline-offset-2 hover:text-neutral-600"
        >
          open /settings/bridge <ExternalLink size={11} />
        </button>
      </div>

      <div className="space-y-4">
        <div className="space-y-1.5">
          <label className="font-mono text-xs text-neutral-500">server url</label>
          <input
            type="text"
            value={apiUrl}
            onChange={(e) => setApiUrl(e.target.value)}
            placeholder="http://localhost:3000"
            className="w-full font-mono text-sm border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400 placeholder:text-neutral-300"
          />
          <p className="text-[10px] text-neutral-400">
            The WorkScanner deployment your messages upload to — yours, or your team&apos;s.
          </p>
        </div>

        <div className="space-y-1.5">
          <label className="font-mono text-xs text-neutral-500">api key</label>
          <input
            type="password"
            value={key}
            onChange={(e) => setKey(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && submit()}
            placeholder="wsk_bridge_…"
            className="w-full font-mono text-sm border border-neutral-200 rounded px-3 py-2 outline-none focus:border-neutral-400 placeholder:text-neutral-300"
            autoFocus
          />
        </div>

        {error && (
          <p className="font-mono text-xs text-red-500">{error}</p>
        )}

        <button
          onClick={submit}
          disabled={submitting || !key}
          className="flex items-center gap-2 font-mono text-sm bg-neutral-900 text-white px-4 py-2 rounded hover:bg-neutral-700 disabled:opacity-40 disabled:cursor-not-allowed"
        >
          {submitting ? (
            <Loader2 size={14} className="animate-spin" />
          ) : (
            <ArrowRight size={14} />
          )}
          connect
        </button>
      </div>

      <p className="text-[10px] text-neutral-400 font-mono leading-relaxed">
        parsed messages upload only to the server you configure above — nowhere else.
        raw databases, attachments, and media never leave this Mac.
      </p>
    </div>
  );
}
