import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface AppInfo {
  name: string;
  version: string;
}

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then(setInfo)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  return (
    <main style={{ fontFamily: "system-ui, sans-serif", padding: 16 }}>
      <h1 style={{ fontSize: 18, margin: 0 }}>{info?.name ?? "AI Meeting Copilot"}</h1>
      <p style={{ margin: "4px 0 0", opacity: 0.7 }}>
        {error ? `Runtime no disponible: ${error}` : info ? `v${info.version}` : "Cargando…"}
      </p>
    </main>
  );
}
