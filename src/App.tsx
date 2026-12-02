import { useEffect } from "react";

import { PasswordDialog } from "@/components/PasswordDialog";
import { Sidebar } from "@/components/Sidebar";
import { bridge } from "@/lib/bridge";
import { Home } from "@/screens/Home";
import { CompareScreen } from "@/screens/CompareScreen";
import { EditScreen } from "@/screens/EditScreen";
import { FormsScreen } from "@/screens/FormsScreen";
import { HtmlScreen } from "@/screens/HtmlScreen";
import { ToolScreen } from "@/screens/ToolScreen";
import { Library } from "@/screens/Library";
import { OrganizeScreen } from "@/screens/OrganizeScreen";
import { RedactScreen } from "@/screens/RedactScreen";
import { ScanScreen } from "@/screens/ScanScreen";
import { SignScreen } from "@/screens/SignScreen";
import { WorkflowScreen } from "@/screens/WorkflowScreen";
import { useJobs } from "@/stores/jobs";
import { applyTheme, useUi } from "@/stores/ui";
import { useVault } from "@/stores/vault";

export function App() {
  const screen = useUi((s) => s.screen);
  const theme = useUi((s) => s.theme);
  const apply = useJobs((s) => s.apply);

  useEffect(() => {
    applyTheme(theme);
  }, [theme]);

  useEffect(() => {
    void useUi.getState().loadRecents();
    const locked = bridge.onVaultLocked(() => {
      useVault.getState().forget();
      void useVault.getState().refresh();
    });
    // Signale l'activité au coffre (verrouillage automatique), au plus
    // toutes les 30 secondes.
    let last = 0;
    const ping = () => {
      const now = Date.now();
      if (now - last > 30_000) {
        last = now;
        void bridge.vaultActivity().catch(() => undefined);
      }
    };
    window.addEventListener("pointerdown", ping);
    window.addEventListener("keydown", ping);
    return () => {
      void locked.then((f) => {
        f();
      });
      window.removeEventListener("pointerdown", ping);
      window.removeEventListener("keydown", ping);
    };
  }, []);

  useEffect(() => {
    const unlisten = bridge.onJobEvent(apply);
    return () => {
      void unlisten.then((f) => {
        f();
      });
    };
  }, [apply]);

  return (
    <div className="flex h-full overflow-hidden">
      <Sidebar />
      {screen.name === "home" && <Home />}
      {screen.name === "tool" && <ToolScreen key={screen.toolId} toolId={screen.toolId} />}
      {screen.name === "sign" && <SignScreen key={screen.path} path={screen.path} />}
      {screen.name === "library" && <Library />}
      {screen.name === "html" && <HtmlScreen />}
      {screen.name === "workflows" && <WorkflowScreen />}
      {screen.name === "scan" && <ScanScreen />}
      {screen.name === "organize" && <OrganizeScreen key={screen.path} path={screen.path} />}
      {screen.name === "edit" && <EditScreen key={screen.path} path={screen.path} />}
      {screen.name === "forms" && <FormsScreen key={screen.path} path={screen.path} />}
      {screen.name === "redact" && <RedactScreen key={screen.path} path={screen.path} />}
      {screen.name === "compare" && <CompareScreen key={`${screen.oldPath}|${screen.newPath}`} oldPath={screen.oldPath} newPath={screen.newPath} />}
      <PasswordDialog />
    </div>
  );
}
