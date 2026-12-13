import { useEffect, useState } from "react";
import { getState, profileGet } from "./api";
import SetupWizard from "./screens/SetupWizard";
import Login from "./screens/Login";
import Dashboard from "./screens/Dashboard";

export default function App() {
  const [screen, setScreen] = useState<"loading" | "setup" | "login" | "dashboard">("loading");
  const [hotelName, setHotelName] = useState("");

  const loadProfile = async () => {
    try {
      const p: any = await profileGet();
      applyTheme(p);
      setHotelName(p.hotelName || "");
    } catch {
      /* first run */
    }
  };

  useEffect(() => {
    (async () => {
      try {
        const s: any = await getState();
        if (s.setup_complete) {
          await loadProfile();
          setScreen("login");
        } else {
          setScreen("setup");
        }
      } catch {
        setScreen("setup");
      }
    })();
  }, []);

  if (screen === "loading") return <div className="boot">MacSuite is starting…</div>;
  if (screen === "setup")
    return (
      <SetupWizard
        onDone={async () => {
          await loadProfile();
          setScreen("login");
        }}
      />
    );
  if (screen === "login")
    return <Login hotelName={hotelName} onSuccess={() => setScreen("dashboard")} />;
  return <Dashboard hotelName={hotelName} onLogout={() => setScreen("login")} />;
}

function applyTheme(p: any) {
  if (!p) return;
  const r = document.documentElement;
  r.style.setProperty("--primary", p.themePrimary || "#1F3B2C");
  r.style.setProperty("--accent", p.themeAccent || "#D10A5F");
  r.style.setProperty("--cream", p.themeCream || "#F7F4EB");
}
