import { useState, useEffect } from "react";
import Onboarding from "./routes/Onboarding";
import Sources from "./routes/Sources";
import ScanProgress from "./routes/ScanProgress";
import { invoke } from "@tauri-apps/api/core";

type Route = "onboarding" | "sources" | "scan";

export type PendingImport =
  | { type: "imessage"; since: string | null; maxGroupSize: number }
  | { type: "whatsapp_db"; since: string | null; maxGroupSize: number }
  | { type: "whatsapp_txt"; paths: string[] }
  | { type: "telegram"; path: string };

interface AuthState {
  hasKey: boolean;
  prefix: string | null;
  apiUrl: string;
}

export default function App() {
  const [route, setRoute] = useState<Route>("onboarding");
  const [auth, setAuth] = useState<AuthState | null>(null);
  const [loading, setLoading] = useState(true);
  const [pending, setPending] = useState<PendingImport | null>(null);
  const [scanKey, setScanKey] = useState(0);

  useEffect(() => {
    invoke<AuthState>("get_auth_state")
      .then((state) => {
        setAuth(state);
        setRoute(state.hasKey ? "sources" : "onboarding");
      })
      .catch(() => {
        setAuth({ hasKey: false, prefix: null, apiUrl: "http://localhost:3000" });
        setRoute("onboarding");
      })
      .finally(() => setLoading(false));
  }, []);

  function startScan(p: PendingImport) {
    setPending(p);
    setScanKey(k => k + 1);
    setRoute("scan");
  }

  if (loading) {
    return (
      <div className="h-screen flex items-center justify-center">
        <div className="font-mono text-xs text-neutral-400">loading…</div>
      </div>
    );
  }

  return (
    <div className="h-screen flex flex-col">
      <Header route={route} setRoute={setRoute} auth={auth} pending={pending} onResumeScan={() => setRoute("scan")} />
      <main className="flex-1 overflow-auto">
        {route === "onboarding" && (
          <Onboarding onAuthenticated={(state) => { setAuth(state); setRoute("sources"); }} />
        )}
        {route === "sources" && auth && (
          <Sources auth={auth} onStartScan={startScan} />
        )}
        {(route === "scan" || (route === "sources" && pending)) && pending && (
          <div className={route === "scan" ? "" : "hidden"}>
            <ScanProgress
              key={scanKey}
              pending={pending}
              onBack={() => setRoute("sources")}
              onDone={() => { setPending(null); setRoute("sources"); }}
            />
          </div>
        )}
      </main>
    </div>
  );
}

function Header({ route, setRoute, auth, pending, onResumeScan }: {
  route: Route;
  setRoute: (r: Route) => void;
  auth: AuthState | null;
  pending: PendingImport | null;
  onResumeScan: () => void;
}) {
  return (
    <header className="border-b border-neutral-200 px-6 py-3 flex items-center justify-between">
      <div className="flex items-center gap-6">
        <span className="font-mono text-sm font-medium tracking-tight">workscanner desktop</span>
        {auth?.hasKey && (
          <nav className="flex items-center gap-4">
            <button
              onClick={() => setRoute("sources")}
              className={`font-mono text-xs ${route === "sources" ? "text-neutral-900" : "text-neutral-400 hover:text-neutral-600"}`}
            >
              sources
            </button>
            {pending && route === "sources" && (
              <button
                onClick={onResumeScan}
                className="font-mono text-xs text-amber-600 hover:text-amber-800 flex items-center gap-1"
              >
                <span className="inline-block w-1.5 h-1.5 rounded-full bg-amber-500 animate-pulse" />
                {pending.type.replace("_db", "").replace("_txt", " txt")} running
              </button>
            )}
          </nav>
        )}
      </div>
      <div className="flex items-center gap-3">
        {auth?.hasKey && auth.prefix && (
          <code className="font-mono text-[10px] text-neutral-400">{auth.prefix}…</code>
        )}
      </div>
    </header>
  );
}
