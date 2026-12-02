import { useEffect } from "react";

import { PasswordDialog } from "@/components/PasswordDialog";
import i18n from "@/i18n";
import { Sidebar } from "@/components/Sidebar";
import { bridge, type OpenRequest } from "@/lib/bridge";
import { Home } from "@/screens/Home";
import { AssistantScreen } from "@/screens/AssistantScreen";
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
    void bridge.prefsGet().then((p) => {
      useUi.getState().setPrefs(p);
      if (p.language) void i18n.changeLanguage(p.language);
    }, () => undefined);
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

  // Fichiers ouverts avec l'app ou par une action rapide du système.
  useEffect(() => {
    const open = (req: OpenRequest | null) => {
      if (!req || req.files.length === 0) return;
      const ui = useUi.getState();
      req.files.forEach((f) => { ui.addRecent(f); });
      const [first] = req.files;
      if (!first) return;
      if (req.action === "sign" || req.action === "edit" || req.action === "organize") ui.go({ name: req.action, path: first });
      else if (req.action) ui.go({ name: "tool", toolId: req.action, files: req.files });
      else {
        ui.setOpened(req.files);
        ui.go({ name: "home" });
      }
    };
    void bridge.launchRequest().then(open, () => undefined);
    const un = bridge.onOpenFiles(open);
    return () => {
      void un.then((f) => { f(); });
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
      {screen.name === "tool" && <ToolScreen key={`${screen.toolId}|${(screen.files ?? []).join("|")}`} toolId={screen.toolId} {...(screen.files ? { initialFiles: screen.files } : {})} />}
      {screen.name === "sign" && <SignScreen key={screen.path} path={screen.path} />}
      {screen.name === "library" && <Library />}
      {screen.name === "html" && <HtmlScreen />}
      {screen.name === "workflows" && <WorkflowScreen />}
      {screen.name === "scan" && <ScanScreen />}
      {screen.name === "assistant" && <AssistantScreen key={screen.path ?? ""} path={screen.path} />}
      {screen.name === "organize" && <OrganizeScreen key={screen.path} path={screen.path} />}
      {screen.name === "edit" && <EditScreen key={screen.path} path={screen.path} />}
      {screen.name === "forms" && <FormsScreen key={screen.path} path={screen.path} />}
      {screen.name === "redact" && <RedactScreen key={screen.path} path={screen.path} />}
      {screen.name === "compare" && <CompareScreen key={`${screen.oldPath}|${screen.newPath}`} oldPath={screen.oldPath} newPath={screen.newPath} />}
      <PasswordDialog />
    </div>
  );
}
